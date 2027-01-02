# Native detail and combat effects

## Native world pixels

The app now defaults to map scale 1. TMP cells retain their authored 60x30
diamonds and live SHP/VXL art draws at one framebuffer pixel per source
pixel at zoom 1. Previously scale 2 sampled every second terrain row and
column and reduced live sprites to half size at the default zoom. Terrain
detail discarded during that map render could not be recovered by zooming.
Explicit scales 2 and 4 remain inspection modes; argument validation now
matches the renderer's supported set of 1, 2 and 4.

This restores source detail rather than inventing higher-resolution art.
Nearest-neighbor enlargement remains deliberate, and fractional zoom can
still alias. The window uses a 1280x800 framebuffer, which the existing
surface presentation scales for the display. Retina/display resizing,
optional filtering and indexed voxel/VPL lighting remain fidelity work.
The sidebar remains 168 framebuffer pixels wide independently of map scale.
Keeping the native terrain buffer costs about four times the old scale-2
buffer memory; EB1 uses about 30.5 MiB instead of 7.6 MiB.

## Retail sheets and routing

Local rules and art resolve the following authored effects:

| Trigger | Rules path | Sheet | Canvas | Frames |
|---|---|---|---|---|
| Tank firing | MTNK/HTNK Primary to weapon Anim | GUNFIRE.SHP | 28x26 | 4 |
| GI firing | E1 Primary=M60 to Anim | MGUN-N through MGUN-NW.SHP | 18x17 | 6 each |
| Vehicle destruction | First entry of type Explosion | TWLT070.SHP | 186x196 | 26 |
| AP shell impact | Fired 105mm/120mm to AP AnimList | S_CLSN16/S_CLSN22.SHP | 148x158 | 13 each |
| Small-arms impact | Fired M60 to SA AnimList | PIFFPIFF.SHP | 28x28 | 12 |
| Human infantry explosion | Lethal warhead InfDeath=3 to General InfantryExplode | S_BANG34.SHP | 148x158 | 13 |
| Human infantry burn collapse | Lethal warhead InfDeath=4 to General FlamingInfantry | FLAMEGUY.SHP | 52x102 | 60 collapse, 216 total |
| Human infantry electrocution | Lethal warhead InfDeath=5 | ELECTRO.SHP | 60x56 | 15 |
| Human infantry Virus death | Lethal warhead InfDeath=8 | VIRUSD.SHP | 186x190 | 35 |
| Human infantry Nuke Melt | Lethal warhead InfDeath=7 | NUKEDIE.SHP | 60x60 | 60 |
| Human infantry Brute smash | Lethal warhead InfDeath=10 to General InfantryBrute | BRUTDIE.SHP | 102x118 | 60 |
| Human infantry Mutate death | Lethal warhead InfDeath=9 to General InfantryMutate | GENDEATH.SHP | 260x304 | 60 |

`105mm` and `120mm` both declare `Anim=GUNFIRE`. M60 declares eight
machine-gun names in screen compass order. Existing facing projection
selects the corresponding entry. The common vehicle `Explosion` list
starts with `TWLT070`; this first slice always selects that first entry.
It does not consume simulation randomness to choose among alternatives.

These effects use the retail `ANIM.PAL`. Source index zero is transparent.
Every frame belongs to the effect; there is no assumed second shadow half.
`Image` redirects are accepted only as bounded simple asset names. Canvas
dimensions must be at most 512x512 and frame counts at most 256 before any
canvas decoding. The SHP parser separately validates headers against actual
bytes. Invalid/missing effects are skipped without hiding world objects.

## Building destruction

The installed `GAPOWR` has a 2x2 foundation and six `Explosion` choices.
All 30 [VERA20k power plant observations](https://github.com/YuriPlanet/vera20k/blob/e1837693bd8b1004bc469e581bc44a6e13fe1454/tools/spatial_oracle/building_death_anims.json)
record four blasts. Starts span ticks 0 to 3 after destruction. Positions
fall within a quarter cell of each cell centre on each axis.

OpenYR applies this pattern to other buildings as an approximation (#947).
A 4x4 `GACNST` gets 16 blasts. The app samples up to 64 cells per building
and chooses from up to 32 valid explosion names. A separate stream seeded
by the tick and entity ID keeps the result repeatable without changing
simulation randomness. The clips retain the lost building's drawing depth.
Impact effects are separate. Exact random choices, debris and secondary
damage remain unverified.

## Presentation policy

`Event::Fired` selects muzzle art from the shooter's type and weapon slot.
`Event::Died` selects destruction art from the destroyed type. Before each
tick the app remembers entity types and positions, preserving effects from
an entity that fires and dies during that same tick. Surviving entities use
their current poses. Single effects use the entity's ground position
with the map's actual terrain-height lift. A configured muzzle can shift
the drawn pixels independently of this ground anchor (#1399).
Ground-position effects and cannon bodies now join units, buildings and
infantry death clips in the footprint painter order (#204). A rear effect
therefore passes behind a foreground body instead of painting through it.
An effect in front retains straight-alpha blending. Effects on a known
building inherit its full foundation, while their draw anchor remains the
actual muzzle/impact/destruction position. This keeps impacts above the
struck building itself and preserves its depth against adjacent structures.
Remembered foundations survive the building's destruction; unknown targets
fall back to an authoritative ground point. Equal-position units or matching
foundations precede their combat art; equal-position cannon bodies precede
transient clips, and clips keep event insertion order. Bibs and unioned
ground shadows remain below bodies, with health bars and UI above all combat art.

This is the existing native ground-plane policy, not original-engine layer
parity. Effect `Layer`, `ZAdjust` and `YSort` overrides, airborne projectile
height, muzzle offsets and interleaving with objects already baked into the
terrain image remain unimplemented or uncalibrated. No new simulation
position, clock, RNG call or saved state is introduced.

Clips play from `Start` (default 0) to exclusive `End` (default actual frame
count). Finite `LoopCount` defaults to 1 and allows 1 through 1024 total
traversals of `[LoopStart, LoopEnd)`, defaulting to the full clip. Any prefix
plays once before the loop and any tail once afterwards. Every endpoint
must lie within the actual sheet and clip. Zero, negative/infinite, malformed
and oversized counts are unsupported optional art. No frame copies or timers
are allocated from loop counts. A positive ARTMD `Rate` holds each frame for
`max(1, floor(900 / Rate))` simulation ticks. Missing `Rate` holds for one tick.
Drawing never advances a clock. `Translucent=yes` defaults to
50 percent transparency, and a valid `Translucency` percentage overrides it.
Straight-alpha blending uses widened integer channels. These timings,
transparency rules, palette lighting and anchors need comparison with the
original game; source-art comparisons do not establish exact engine parity.

The cache holds at most 64 decoded effect frames and 128 clip definitions.
Both histories evict their oldest entries, including missing optional art.
New definitions remain eligible when metadata history is full (#430); evicted
animation/particle definitions reload from the same immutable asset data.
Hits do not reorder the FIFO or advance playback. Authored positive/negative
churn checks retain separate clocks/alpha, anchors, expiry and exact source
pixels. Retail smoke and combat source frames plus a complete EB1 smoke
composition verify reconstruction after 128 missing definitions. This does
not establish original-game cache policy or animation timing.
At most 256 effects remain active; the oldest is dropped when full. Expired
clips disappear on simulation updates even without redraws. Cache keys use
resolved source frames rather than elapsed ticks. Rendering effects does not
mutate sim hashes, snapshots or RNG.

## Resuming visible effects

Each session records visible unit flashes, occupied window flashes and
identified impacts as it steps, even without a renderer (#1091). The
[version 9 save](save.md#visible-effects-1091) stores the last 256 cues
you could see when they occurred, for up to 120 ticks. The loader checks
sight again and resolves the clips from the current art. It keeps the
emission tick, so a four-tick flash loaded at age one lasts three more
ticks. Missing or expired clips stay off screen. No event or sound is
sent again.

A unit removed on its firing tick cannot provide a pose for the history.
A destroyed vehicle leaves its last visible position and kind in the
cue list (#1223). Its explosion resumes at the saved age. History can
include expired clips because a session can advance without loading art.

A destroyed building leaves one record with its original footprint and
the visible samples (#1225). The live scene and the loader both seed a
private stream from the destruction tick and building ID. They draw each
offset, clip and delay in the same order, even for samples the player
cannot see. This preserves later choices across partial sight. A delayed
blast waits for its original start tick. A recent window flash or impact
can use the lost footprint for its offset and depth after the host is
gone. Rubble and selection still follow the actual state of the map.

A visible fatal hit on infantry keeps the lethal weapon, victim type,
owner, facing and position (#1226). Loading resolves the death sequence
at its original age. The EB1 test loads at age eight for nine weapons,
compares the full frame and checks each sequence to expiry. Unsupported
clips stay absent. Both cases use the [version 14 save](save.md#destroyed-buildings-and-infantry-1225-1226).

The [version 13 save](save.md#particle-history-1219-1220) also retains
visible vehicle smoke and missile segments. The session advances both
lists once a tick, including ticks without a draw. A puff needs a visible
emission point and a segment needs both ends in sight. Losing sight
discards the entry, so revisiting the area cannot bring it back.

## Warhead impacts

Every new shot retains its original weapon identity and delivered damage,
before target armour. Instant hits and projectile arrival emit an `Impact`
with the target's actual position. Impact is distinct from positive health
damage: armour can reduce a hit to zero without erasing its visual arrival.
A shell remains in flight after its shooter dies (#119). Its origin is saved
with the projectile, so loading does not require a remembered shooter or
guess a weapon from the victim's type. Target loss still discards the homing
projectile under the current combat model.

Between ticks a moving unit is still approaching its current position.
For the arrival tick only, draw the hit and sort it at the visible
survivor's exact displayed position (#1460). Keep the fractional
coordinates through the visibility and depth checks. A fraction of
a lepton can put the effect behind the vehicle. Project the hit with
the same camera origin as the vehicle and round the screen anchor
before applying the sprite offset.
A final line segment uses the same endpoint when the shooter, weapon
and both ends of the last step identify it uniquely. Resolve trajectory
offsets before adjusting the displayed endpoint. After that tick the
blast stays at the impact site as the unit moves on.

A missing or hidden target, a building and a hidden display sample
keep the world coordinates. Both the hit site and the displayed point
must pass the visibility checks. Saved trails retain their original
endpoints. Reload starts at the simulation pose. Impact audio, damage,
rocking and the flight model keep their original inputs.

In the crossing test the target travels 45 leptons along each axis
on tick 28. At twice the native scale the earlier hit appeared 10.55
pixels ahead at the beginning of that tick. Rounding to the nearest
lepton hid the blast on samples 3, 6 and 8. The test removes the
effect and compares the actual frame with and without it. With the
shared pose the blast changes 268 pixels on each of eight samples.
These measurements describe the OpenYR presentation clock.

Weapon identities use case-insensitive FNV-1a over the rules ID. Both creation
and lookup reject ambiguous IDs rather than assigning another weapon's art.
The identity is independent of registry insertion order. Unknown sources and
legacy in-flight shots without provenance retain gameplay but omit impact art.
Neither provenance nor output events affect state hashes or consume RNG.

The retail `AnimList` comment establishes increasing damage order. The
modding field documentation for [AnimList](https://modenc.renegadeprojects.com/AnimList)
specifies 25-point bands of delivered damage, clamped to the final entry;
target-dependent reductions do not select the band. OpenYR follows that
documented rule for ordinary target impacts. Thus 105mm's 65 damage selects
AP's last entry, S_CLSN22, while M60's 15 damage selects SA's PIFFPIFF.
Boundary tests cover 24/25 and 49/50, zero/negative damage and large values.
This is a data/documentation comparison, not a controlled original-game
timing observation. No implementation source was used.

The existing bounded effect decoder supplies ANIM.PAL pixels, transparency,
one-shot playback and terrain-height anchoring. The impact starts at age zero
on its arrival tick and pauses with the simulation. Loading resumes recent
visible impacts and preserves in-flight shot origins. The exact anchor, depth,
normal lighting and cadence remain provisional, as above. Random EMEffect
selection is omitted. The same band now selects the animation's
[impact sound](audio.md#impact-sounds-1447). Water-cell splashes, special
warhead overrides, craters and scorch remain open.

Ordinary infantry `Die1`/`Die2` sequences now use the lethal shot's explicit
warhead selector and retain victim art and owner outside the sim. Their
unit-palette bodies and shadows follow world depth ordering; see
`docs/formats/shp.md` for layout, limits and the provisional playback policy.
`FatalHit` records only the first positive-health transition to death;
later same-phase impacts cannot change its cause. Recent clips resume on
load. Newly arriving saved shots can start new ones.

Projectile trails and other projectile classes, smoke/fire, debris,
environmental animations, other special infantry deaths and special weapon
effects remain in #102. Exact destruction selection and original compositing
remain there too.

## Electrocution deaths

Retail `RULESMD.INI` comments define `InfDeath=5` as electro. Both
`ElectricBolt`/`Shock` and `TankBolt`/`Electric` declare that selector.
`ARTMD.INI` labels `[ELECTRO]` as the infantry Tesla zap animation, with
`Layer=ground`, `LoopEnd=3`, `LoopCount=5`, `Scorch=yes` and
`Report=InfantryZap`. It declares no palette override, shadow, transparency,
start, end or rate. `RA2.MIX/CONQUER.MIX/ELECTRO.SHP` has 15 frames on a
60x56 canvas; every frame decodes with `ANIM.PAL`. There is no shadow half.
These are local retail data observations, without engine source inspection.

The actual lethal weapon now selects this generic clip for registered
infantry without `NotHuman=yes`. Animals, vehicles, aircraft, buildings,
unknown weapon sources and unsupported selectors receive no guessed generic
death. The clip ignores victim facing and house remap. Missing or invalid
optional art suppresses the clip without restoring a standing victim.
Non-human special deaths and per-type death overrides remain unverified.

Electrocution uses the same retained fatal pose and world painter order as
ordinary infantry deaths, rather than the transient overlay pass above all
objects. It has no selectable entity, health bar, occupancy or sim timer.
The native loop policy repeats frames 0..3 five times, then plays 3..15.
With no `Rate` override, its 27 phases occupy ages 0 through 26 and expire
at age 27. The original engine's loop endpoints, loop count semantics,
anchor and palette lighting still need comparison.
The declared scorch and animation report are not applied by this slice;
existing unit death audio remains unchanged.

The existing 256-actor death bound and 64-frame effect cache also bound
electrocution. Repeated phases share the 15 decoded source frames. Updates
expire clips without redraws. Retained in-flight weapons can cause
new deaths after restore. Tests check all source
frames, loop boundaries, the tail, extreme ages/rates/counts, eligibility,
missing art, saved flights after shooter loss and unchanged sim/save bytes.
The controlled compositor proof adds a retail Tesla Trooper to the test's
type registry because the Allied sandbox does not offer that unit. It fires
its actual ElectricBolt at a GI; ordinary GI/IFV proofs remain alongside it.

## Nuke Melt deaths

Retail `RULESMD.INI` comments explicitly name `InfDeath=7` as Nuke Melt.
`DESO` declares `Primary=RadBeamWeapon`, whose `RadBeamWarhead` uses that
selector with `Radiation=yes`. `RadEruptionWarhead`, `RadSite`, `NUKE`,
`DiskWH` and `AntiPerson` also declare selector 7. The death selector, not
the radiation flag or the shooter's current type, determines the clip.
This slice renders fatal weapon hits; it adds no radiation-field damage.

`ARTMD.INI` has `[NUKEDIE]` with `Scorch=yes`, `Layer=ground` and
`Report=InfantryMelt`. There is no image, palette, transparency, rate, start,
end or loop override. `RA2.MIX/CONQUER.MIX/NUKEDIE.SHP` is 26,584 bytes,
60x60 pixels with 60 frames. Independently decoded `ANIM.PAL` canvases show
a green figure collapsing into a puddle, then disappearing. All 60 frames
are body art, without a shadow half. These are observations from the local
retail data, without original engine source inspection.

The shared special-death route accepts explicit lethal selector 7 for
registered infantry without `NotHuman=yes`. It retains the actual fatal
pose and joins the world painter order, sharing the existing actor/frame
bounds and ignoring house remap and facing. Animals, other techno classes,
unknown sources and missing or malformed optional art get no guessed melt.
The saved lethal weapon still resolves after its shooter disappears; the
victim remains absent from occupancy, selection and simulation state.

Each source frame occupies one tick, from age 0 through 59. The clip expires
at age 60. Repeated redraws do not advance it.
Original timing, palette lighting, scorch, animation reports, per-type
overrides and non-human exceptions remain unverified in #102.
Source comparisons do not establish original-engine parity.

Tests compare all 60 source canvases and anchors, then check eligibility,
optional-art failure, expiry at normal/extreme ages and saved flights after
shooter loss. The controlled EB1 compositor fixture registers a retail
Desolator and fires its actual RadBeamWeapon at a GI. Per-frame exports
include simulation ticks and hashes, and composition preserves complete
save bytes. Export with
`OPENYR_INFANTRY_DEATH_PROOF=<external-dir> cargo test -p yr-app --bin openyr retail_infantry_death_composition_proof -- --nocapture`.

## Yuri head-pop deaths

Retail `RULESMD.INI` comments explicitly name `InfDeath=6` as Yuri head
explode. `[General] InfantryHeadPop=YURIDIE` selects the generic art.
`YURI` declares `Secondary=PsiWave`, which uses `PsiPulse` and selector 6.
`SuperPsiWave` and `CRSuperMindBlast` use `SuperPsiPulse`, also selector 6.
Both warheads declare `PsychicDamage=yes`; the death selector determines
the clip independently of that flag. The controlled proof deploys a Yuri
Clone one cell from its victim, and the wave kills it, as
[rules.md](rules.md#psychic-waves) describes. It has not been compared with
the original.

`ARTMD.INI` declares `[YURIDIE]` with `Scorch=yes`, `Layer=ground` and
`Report=InfantryPsyCrush`. Its `AltPalette=yes` line is commented out.
There is no active image, palette, transparency, rate, start, end or loop
override. `RA2.MIX/CONQUER.MIX/YURIDIE.SHP` is 26,864 bytes, with 30 frames
on a 230x150 canvas. Independent SHP decoding and `ANIM.PAL` comparison
check every source frame; there is no shadow half. These are retail data
observations without original engine source inspection.

The shared special-death route now resolves the general setting for lethal
selector 6 on registered infantry without `NotHuman=yes`. It retains the
actual fatal pose and uses world painter order, ignoring facing and house
remap. Missing, invalid or malformed optional art suppresses the clip without
restoring the dead victim or hiding other objects. Other techno classes,
animals and unknown sources receive no guessed generic death.

The existing bounded effect cache and actor limit apply. Frames occupy
ages 0 through 29 and expire at age 30.
Original timing, anchor, palette lighting, scorch, animation reports and
non-human/per-type exceptions remain unverified in #102. Saved flights
can cause a new death even after
the shooter disappears. Tests verify general-setting overrides, all source
pixels, expiry, eligibility, optional-art failure, saved-flight provenance
and unchanged hashes/save bytes. The shared compositor proof exports every
age through expiry using the same command documented for Nuke Melt above.

## Virus deaths

Retail `RULESMD.INI` comments name `InfDeath=8` as Virus explosion.
`VIRUS` declares `Primary=Virusgun` and `ElitePrimary=VirusgunE`; both
weapons use the `Virus` warhead and selector 8. `[General] InfantryVirus=VIRUSD`
selects the generic clip. The general setting remains authoritative when
map rules override it.

`ARTMD.INI` declares `[VIRUSD]` with `Scorch=yes`, `Layer=ground`,
`Report=VirusVictimSwell`, `SpawnsParticle=VirusCloud1` and `NumParticles=3`.
There is no image, palette, transparency, rate, start, end or loop override.
`RA2MD.MIX/CONQMD.MIX/VIRUSD.SHP` is 60,728 bytes, with 35 frames
on a 186x190 canvas. All frames are body art, without a shadow half.
Source comparisons use
`ANIM.PAL`, expanded from six-bit channels with transparent index zero.
These are observations from retail data, without original code inspection.

Explicit lethal selector 8 now uses the shared bounded special-death path
for registered infantry without `NotHuman=yes`. It retains the actual fatal
pose, joins world painter order and ignores house remap and facing.
Missing, unsafe or malformed optional art suppresses the clip without
restoring the dead victim. Other techno classes, animals and unknown
sources receive no guessed Virus death.

The clip plays all 35 frames over ages 0 through 34 and expires at age 35.
Drawing never advances the clock. Tests compare
all source canvases, check general-setting overrides and optional-art failure,
and retain the lethal weapon through saved flights after shooter loss.
The controlled EB1 fixture registers the retail Virus and fires its actual
Virusgun at a GI. Composition preserves simulation hashes and complete
save bytes; the shared proof command above exports every age through expiry.
Original timing, anchor, lighting, gas particles, scorch, animation reports
and non-human/per-type exceptions remain in #102. Source agreement does
not establish original-engine playback parity.

## Brute smash deaths

Retail `RULESMD.INI` names `InfDeath=10` as getting smashed into pieces by
a Brute. `[General] InfantryBrute=BRUTDIE` selects the generic death art.
`BRUTE` declares `Primary=Punch`, which uses `Battering` and selector 10.
`PunchE`, `Smash`, `SmashE`, `TRexBite` and `TRexInfBite` also resolve to
selector 10. The route follows the actual lethal weapon, independently of
its shooter's type or the victim's current owner. Mutation uses selector 9;
its rendering is covered under Mutate deaths below, and the mutation
transform itself remains separate simulation work.

`ARTMD.INI` declares `[BRUTDIE]` with `Scorch=yes`, `Layer=ground` and
`Report=InfantryPsyCrush`. Its `AltPalette=yes` line is commented out. There
is no active image, palette, transparency, rate, start, end or loop override.
`RA2MD.MIX/CONQMD.MIX/BRUTDIE.SHP` is 13,336 bytes, with 60 frames on a
102x118 canvas. Independent SHP decoding compares every source canvas
against `ANIM.PAL`; there is no assumed shadow half. These are retail data
observations without original engine source inspection.

Registered infantry without `NotHuman=yes` receive the configured clip
at their actual fatal-hit position and facing in world painter order.
The generic art ignores facing and house remap. Missing general settings,
invalid names, malformed optional art, unknown sources and non-human victims
receive no guessed replacement. The existing actor and cache limits apply.
Rendering never restores occupancy or selection for a dead victim.

The clip occupies ages 0 through 59 and expires at age 60. Redraws do not
advance it. Original timing, anchor,
palette lighting, scorch, animation reports and non-human/per-type exceptions
remain unverified in #102.

Tests cover every source frame and anchor, eligibility, general-setting
replacement/removal, optional-art failure, expiry at normal/extreme ages,
saved lethal provenance after shooter loss and unchanged hashes/save bytes.
The shared controlled compositor fixture registers a retail Brute and fires
its actual Punch at a GI one cell away. Per-age exports include ticks and
state hashes, using `OPENYR_INFANTRY_DEATH_PROOF` as documented above.

## Mutate deaths

Retail `RULESMD.INI` assigns `InfDeath=9` to the `Mutate` and
`MutateExplosion` warheads. No retail weapon section carries either
warhead. `[SpecialWeapons]` exposes them as `MutateWarhead` and
`MutateExplosionWarhead` for the Genetic Mutator, and `[General]`
declares `MutateExplosion=yes`. `[General] InfantryMutate=GENDEATH`
selects the generic death art. These are observations from retail data,
without original code inspection.

`ARTMD.INI` declares `[GENDEATH]` with `Layer=ground`,
`Report=InfantryMelt`, `MakeInfantry=0`, `Shadow=no` and
`StartSound=GeneticMutatorActivate`. There is no image, palette,
transparency, rate, start, end or loop override.
`RA2MD.MIX/CONQMD.MIX/GENDEATH.SHP` is 118,304 bytes, with 60 frames
on a 260x304 canvas. All frames are body art, without a shadow half.
Source comparisons use `ANIM.PAL`, expanded from six-bit channels with
transparent index zero.

Explicit lethal selector 9 now uses the shared bounded special-death
path for registered infantry without `NotHuman=yes`. It retains the
actual fatal pose, joins world painter order and ignores house remap
and facing. Missing general settings, invalid names and malformed
optional art suppress the clip without restoring the dead victim.
Other techno classes, animals and unknown sources receive no guessed
Mutate death.

The clip plays all 60 frames over ages 0 through 59 and expires at age 60.
Drawing never advances the clock.
Tests compare all source canvases, check general-setting overrides
and optional-art failure, and exercise selector 9 directly, because
no simulated weapon fires the Mutate warheads yet. The Genetic
Mutator superweapon and the infantry-to-Brute mutation transform are
separate simulation work. Original timing, anchor, lighting, scorch,
animation reports and non-human exceptions remain unverified in #102.
Source agreement does not establish original-engine playback parity.

## Infantry explosion deaths

Retail `RULESMD.INI` names `InfDeath=3` as flying death and declares
`[General] InfantryExplode=S_BANG34`, described as the animation when infantry
explodes. Tank weapons `105mm` and `120mm` use `AP`, which explicitly selects
3; `120mmx` uses `ApocAP` with the same selector. `SonicZap` also selects 3.
These observations come from installed rules, including the EXPANDMD01
rules override, without original engine source inspection.

`ARTMD.INI` declares `[S_BANG34]` with `Normalized=yes`, `Translucent=yes`,
`Report=Explosion10`, `UseNormalLight=yes`, `Crater=yes` and `Scorch=yes`.
There is no active image, rate, start, end or loop override.
`RA2.MIX/CONQUER.MIX/S_BANG34.SHP` is 7,008 bytes, with 13 frames on a
148x158 canvas. Every independently decoded source canvas is compared with
`ANIM.PAL`, transparent index zero and the existing 50-percent translucency
policy (alpha 127). The canvas anchor is (74,79); no shadow half is assumed.

Generic death sheets use straight-alpha effect blending at their world
painter position and bypass the unit shadow union (#192). This preserves
translucent color instead of discarding it in the opaque unit body pass.
Ordinary Die1/Die2 retain their body and shadow passes.

The initial native presentation resolves the general setting for explicit
lethal selector 3 on registered human infantry. It uses the actual fatal-hit
position in world painter order and ignores facing and house remap. The
route does not infer eligibility from the shooter's type. Invalid or missing
settings, unknown sources, non-human victims and malformed optional art
receive no guessed clip. Existing bounded actor and frame caches apply.

Ages 0 through 12 cover all 13 frames. The clip expires at age 13. Original
flying fragments, movement, cadence, anchors, palette lighting, normalization,
crater/scorch and animation reports remain unverified in #102. Presentation
never changes simulation state or restores a dead actor.
Saved flights retain the lethal weapon and can create
new clips after shooter loss.

Tests check all source pixels and alpha, human eligibility, general-setting
replacement/removal, optional-art failure, expiry including extreme ages,
saved-flight provenance and unchanged simulation hashes/complete save bytes.
The shared compositor fixture fires a real retail MTNK `105mm` shell at a GI
two cells away and exports per-age ticks/hashes with
`OPENYR_INFANTRY_DEATH_PROOF`, as documented above. The ordinary impact effect
remains independent; removing the death layer provides a same-tick comparison.

## Initial burn collapse

Retail `RULESMD.INI` names `InfDeath=4` as burn death and selects
`[General] FlamingInfantry=FLAMEGUY`. Initiate `PsychicJab` and its elite
variant use `SAFlame`, which selects 4. Mirage `MirageGun` and its elite
variant use `MirageWH`, also selecting 4. The route follows the lethal
weapon, independently of the current shooter type and victim owner.

`ARTMD.INI` declares `[FLAMEGUY]` with `IsFlamingGuy=true`,
`RunningFrames=6`, `LoopCount=1` and `Rate=500`. The installed
`RA2.MIX/CONQUER.MIX/FLAMEGUY.SHP` is 63,112 bytes, with 216 frames on a
52x102 canvas. Contact-sheet inspection shows eight six-frame running
groups at 0-47, a collapse at 48-107 and an empty trailing half at 108-215.
Every trailing frame has an empty SHP header. These observations come from
retail INI/SHP data, without original engine source inspection.

This initial stationary presentation plays only the collapse at the actual
fatal-hit position. For `IsFlamingGuy=true`, the bounded effect loader
requires a positive `RunningFrames`, an even sheet count and a nonempty
collapse after eight running groups. Explicit start/end and loop ranges
must stay within that collapse. Missing, invalid, overflowing or out-of-range
layout values suppress the optional clip before canvas decoding. The same
limits on canvases, actors and caches as other generic deaths apply.

Human infantry with an explicit lethal selector 4 resolve the configured
general setting. Other classes, non-human infantry, unknown provenance and
missing or malformed optional art receive no guessed burn clip. The art
uses the existing `ANIM.PAL` and effect blending policy without house remap,
in world painter order. It creates no simulation entity or occupancy.

`Rate=500` holds each frame for one simulation tick. The clip uses source
frame `48 + age` and expires at age 60. Tests compare all 60 independently
decoded collapse canvases and anchors at that cadence. Redraws preserve
the simulation hash and complete save bytes. Saved flights can still
create burns after shooter loss. The controlled EB1
proof registers a retail Initiate and fires its actual PsychicJab at a GI,
using `OPENYR_INFANTRY_DEATH_PROOF` as documented above.

Directional running, motion and the run-to-collapse transition are not yet
implemented. Original cadence, facing, palette lighting, shadow treatment,
reports and corpse persistence remain unverified in #102. Source-pixel
agreement does not establish original-engine parity.

## Cannon bodies and travel

Retail `RULESMD.INI` resolves MTNK's `105mm` and HTNK's `120mm` to `Cannon`,
with `Speed=40`, `Image=120MM` and `Arcing=true`. The corresponding art section
is empty. `RA2.MIX/CONQUER.MIX/120MM.SHP` is 48 bytes, one 24x24 canvas with
12 opaque pixels. Static projectile bodies now decode every pixel with the
current theater's unit palette, transparent index zero and no shadow half.
The retained weapon identity selects the projectile image independently of
the current shooter or target. The renderer accepts one-frame SHP bodies,
caps canvases at 128x128 and caches at most 128 weapon sources. Missing or
ambiguous sources, invalid names/data, invisible types, animated sheets, unsupported directional layouts and voxel projectiles have no
guessed body.

The previous rules conversion used `Fix::from_int(Speed * 4)` and multiplied
velocity by an extra 256 (#122). The current native policy uses raw leptons:
Speed 40 becomes 160 leptons/tick. A stationary four-cell test therefore
fires on tick 1 and impacts on tick 7, with a saved flight continuing exactly.
Negative/overflowing physical velocities and values outside the save domain
are rejected. `Inviso=yes` uses an instant hit regardless of its unused Speed;
retail M60/InvisibleLow declares Speed 100 but fires and impacts on tick 1.
The existing no-projectile and zero-speed paths remain instant. A named but
undefined projectile is incomplete weapon data and is rejected.

This corrects an internal unit mismatch; the factor of four is still a native
policy pending controlled original observation in #19. Flight positions keep
a shared speed budget across both axes in current matches. Legacy
matches still clamp each axis independently. Original arcing height,
barrel launch offsets, collision, trajectories, trails, palette lighting and
art-specific layers against tall objects remain unimplemented or uncalibrated.
Bodies draw
at the authoritative ground position with terrain lift, in world footprint
order alongside bodies and transients. Equal-position transients follow cannon
bodies. No new flight clock or physics approximation is added by rendering.
Save/load immediately reconstructs the body from saved position/provenance;
old flights without provenance omit optional art. Rendering never changes
the sim, save bytes or RNG.

## Vehicle rocking on impact

Installed `RULESMD.INI` gives `ParaDropWeapon` and `HoverMissile` the same
`AAHeatSeeker2` projectile. Their warheads differ. `MaverickHE` sets
`Rocker=yes` and `CellSpread=1`, while `HE` sets `Rocker=no`.
`[AudioVisual]` sets `DirectRockingCoefficient=1.5`. HTNK has
`Weight=3.5`.

A visible impact with positive damage and a unique weapon source can rock
surviving vehicles and ships when the warhead opts in. A direct hit uses
the final segment recorded on that particular impact (#1415). Both ends
must be visible. Instant and stationary hits can use the visible shooter's
position. Nearby vehicles lean away from the impact within the configured
spread. Hidden units are excluded. The locomotor decides whether a type rocks
([the table](vxl.md#sloped-bodies-and-ground-shadows-1911)), sprites never do,
and `Weight=-1` switches it off
([Weight](https://modenc.renegadeprojects.com/Weight)). The original game
reads `IsTilter` and does nothing with it
([IsTilter](https://modenc.renegadeprojects.com/IsTilter)), so a Chaos Drone
with `IsTilter=no` rocks too (#1911). The voxel assembly
rotates about its ground anchor before lighting and projection. The route,
facing, shadow and simulation coordinates stay unchanged.

ModEnc describes two things that OpenYR does not do yet (#1917). A
[rocking](https://modenc.renegadeprojects.com/Rocker) warhead with any spread
reaches seven by seven cells there, and a vehicle that is turned right over
is destroyed.

Twelve installed warheads set `Rocker=yes` with positive `CellSpread` and
`PercentAtMax` (#1434). OpenYR estimates the visual response by interpolating
from full strength at the centre to `PercentAtMax` at the radius. The
fraction defaults to zero and is limited to the range 0 to 1. No spread
means no nearby motion. For example, V3WH retains a quarter at one cell.
One lepton further away there is no response. This calculation only
affects the vehicle pose.

Of the 559 distinct types, 12 name a `DeathWeapon` (#1435). Four reference
a rocking warhead. Only YAPPPT also sets `Explodes=yes`. A visible fatal
hit adds its own impulse once, separately from the arriving shot. The
display uses the weapon's damage times `DeathWeaponDamageModifier`
(default one), truncated to an integer. YAPPPT scales 250 by 0.01 to
two. A sale or removal has no lethal hit. DISK, BPLN and SPYP lack the
explicit explosion flag and their crash timing is unverified.

Two shots with identical weapon, damage, shooter and target can still
arrive from different directions. The authored test fires from six cells
away, drives past the target and fires from two cells away on the other
side. At 16 leptons per tick and 64 ticks between launches, both shots
arrive on tick 97. The two equal impulses cancel and the vehicle loses
160 health. The single-shot control still leans on tick 99.

The response is an estimate. The initial scale in 1/256 radians is six
times the square root of damage divided by weight, capped at 64 after
applying the direct coefficient or linear distance falloff. The default
weight is one. A damped sine reverses every six ticks and ends at tick
18 after the hit. Display frames sample fractional ticks. At most 64
vehicles retain motion, which expires on loss of sight.

A second hit used to reset the vehicle to level. OpenYR now samples the
existing lean and angular velocity at contact (#1409). The lean sets the
cosine term of the new swing. The sine term carries the velocity, with a
correction for restarting the decay, plus the new impulse. Opposite
impulses on the same tick cancel before applying the angular limit.
The authored two-shot test records the same lean of [26, -26] with and
without the second hit at tick 26. By tick 27 the paired hits give
[37, -37] and the single hit gives [20, -20]. These are measurements of
the renderer. The physical constants remain estimates.

## Directional missile bodies

Retail `RULESMD.INI` gives IFV (`FV`) `Primary=HoverMissile`. That weapon
uses `AAHeatSeeker2`, whose `Image=DRAGON` is declared with `Rotates=yes`
in `ARTMD.INI`. Aegis `Medusa` uses `MedusaProjectile` and `Image=MEDUSA`,
also rotating. `RA2.MIX/CONQUER.MIX/DRAGON.SHP` is 1,384 bytes with 32
24x16 canvases. `MEDUSA.SHP` in the same archive is 1,832 bytes with 64
19x19 canvases; its trailing 32 headers are empty. Numbered contact sheets
show a complete directional turn in the first 32 canvases. These are retail
INI/header/pixel observations, without inspecting original instructions.

The four diagonal frames (4, 12, 20 and 28) in DRAGON have opaque
pixel axes of 28.9, -24.5, 27.7 and -28.2 degrees from horizontal.
These are close to the 26.6 degree slope of a projected map axis.
MEDUSA's diagonals have slopes of plus or minus 45 degrees. Applying the
screen projection a second time to DRAGON selects frame 6 for a step
along negative map X. Frame 6 measures 11.8 degrees, frame 4 measures
28.9 degrees.

At load time compare the variance of the opaque pixels along both
candidate axes for all four diagonals. Use map directions only when all
four favour the expected half-height slope. Otherwise use the projected
screen step. Select the nearest of 32 directions counterclockwise from
up using the current homing step, including after shooter
loss and on the first draw after load. No flight state is added. These
measurements check the long axis of each sprite. Original frame-zero
orientation, timing and rounding at direction boundaries remain unverified.

Only 32-frame rotating sheets and 64-frame sheets with an entirely empty
trailing half are supported. Ambiguous counts, nonempty trailing halves,
animated/voxel bodies, unsafe image names, invisible projectiles and malformed
optional assets are omitted. Canvases remain capped at 128x128. At most 128
weapon sources and 64 decoded body frames are cached; eviction reconstructs
pixels from the original bytes. Static one-frame cannon bodies keep their
existing path. Rendering uses the current theater's unit palette with index
zero transparent, canvas-center anchors, no assumed shadow half and the shared
world-depth pass. It changes no flight physics, RNG, hash or save schema.

`DRAGON` declares `UseLineTrail=yes`, `LineTrailColor=216,216,255` and
`LineTrailColorDecrement=16`; `MEDUSA` declares `UseLineTrail=yes`,
`LineTrailColor=208,208,208`, `LineTrailColorDecrement=12` and `SpawnDelay=2`.
The line renderer uses these fields. Launch height, trajectories, lighting
and nonempty shadow halves still need calibration (#102).

```sh
cargo test -p yr-render projectiles -- --nocapture
OPENYR_MISSILE_PROOF=/tmp/openyr-missiles cargo test -p yr-app --bin openyr retail_missiles -- --nocapture
```

The controlled EB1 compositor fixture fires actual retail IFV HoverMissiles
in eight directions, destroys the shooter and compares visible/hidden bodies
at tick 3 with identical gameplay hashes. Repeated redraws preserve complete
save bytes. Restoring the in-flight snapshot and rebuilding the sprite bank
reproduces the full frame. The target then moves and the flight still arrives.
The exports include full native frames, same-tick hidden-body comparisons,
state/motion JSON and an in-flight save, all outside git. Independent source
checks compare all 32 DRAGON and 32 MEDUSA canvases and verify anchors, empty
halves, cache bounds and reconstruction after eviction. Synthetic cases reject
hostile dimensions/counts and unsupported layouts before canvas decoding.

## Spawned missile flight

The installed base rules have four launcher types whose weapon declares
`Spawner=yes` and whose `Spawns` entry names an aircraft with
`MissileSpawn=yes` (#1400). V3 uses V3ROCKET, DRED and VLAD use DMISL,
and BSUB uses CMISL on its secondary. The last resolves to the BSUBMISL
art section. The launcher weapon has an invisible projectile. Its own
damage and warhead describe the order, not the airborne payload.

Resolve the aircraft's one matching type key in General, its Damage,
PauseFrames, TiltFrames, Acceleration and Altitude fields, and the corresponding
Warhead key in CombatDamage. The V3Rocket prefix shortens to V3 for the
warhead. Only V3WH explicitly enables vehicle rocking among these three
regular payloads. Multiple owners of a weapon must agree on its aircraft.
Ordinary aircraft spawners do not qualify.

The simulation uses the launcher's range and reload interval. It waits
the configured pause and tilt counts for each homing shot. A
secondary launcher is selected for known land targets. Water retains the
primary. The target's armour scales the payload damage once on launch.
Only arrival applies it. Losing the target cancels the flight. Losing
the launcher leaves it in flight.

The installed Acceleration values are 0.4 for V3Rocket, 0.8 for DMisl
and 1.0 for CMisl (#1403). The engine treats these as gains in aircraft
Speed per horizontal tick, starting from rest and capped at Speed.
Both use the current conversion of four leptons per tick per speed
unit. Travel smaller than a lepton carries over on each axis, including
when tracking a moving target. Missing, malformed or non-positive
acceleration keeps the previous constant speed. The first four steps
of a straight flight in the installed rules test are 1/3/5/7, 3/6/10/13
and 4/8/12/16 leptons respectively.

The display hides the body during the pause and eases it from the firing
point to the configured altitude during the tilt interval. A quadratic
descent uses travelled and remaining visible distance. Sight and depth
use the ground point. Projection uses only observed destinations.
After lift, accelerated shots point along the visible path even when
the next step rounds to zero. The speed and acceleration conversions,
trajectory and delay still need runtime measurements. Interception and
elite upgrades remain open.

## Missile racks and launchers

The installed rules and art give four vehicles a separately spawned
missile. Three set `NoSpawnAlt=yes` and have a second VXL and HVA pair
with `WO` appended to the image stem. BSUB has neither. DEST and CDEST
also have the flag and paired art, but their spawn is an aircraft.

| Vehicle | Payload | Slots | Replenishment in ticks | Empty model |
| --- | --- | ---: | ---: | --- |
| V3 | V3ROCKET | 1 | 400 | V3WO |
| DRED | DMISL | 2 | 80 | DREDWO |
| VLAD | DMISL | 2 | 80 | VLADWO |
| BSUB | CMISL | 2 | 80 | None |

OpenYR uses the saved timers to switch the body and its shadow on
release of the last missile. A pending second shot still counts as
loaded. The first slot to replenish brings back the loaded model.
The weapon cooldown can end at a different time. The exact visual
switch point in the original game has not been measured.

The installed launcher test fires at a stationary target nine cells
away. With one volley starting at tick 1 the empty interval is ticks
1 through 400 for V3 and 2 through 80 for DRED and VLAD. The sprite
test alternates loaded and empty requests at 16 headings per vehicle
with a one-model cache. All three optional models differ at every
heading. BSUB keeps the same body.

The other missile weapons use ordinary projectile references. A scan
of 559 types and 261 firing references, including numbered, occupied
and elite slots, grouped the following launchers by projectile.

| Projectile | Firing types |
| --- | --- |
| AAHeatSeeker | APOC, NASAM |
| AAHeatSeeker2 | GGI (deployed), FV (normal and passenger weapon), CAOUTP |
| MedusaProjectile | AEGIS |
| AirToGroundMissile | ORCA, BEAG, BPLN |

Some unrelated weapons reuse missile art. HORNET, ASW and PDPLANE
include bombs, collisions or a drop. WEEDGUY has a cluster weapon
and a separate launch trigger. A shared image does not tell us
whether a hit rocks a vehicle. Of the four spawned launchers and
the ten ordinary loadouts above, only V3 sets `Rocker=yes` on its
impact warhead. The installed blast test checks nearby tanks too.

## Missile pitch and contact

The installed General section gives the following pairs of
`PitchInitial` and `PitchFinal` values. Each corresponding art section
declares a voxel body. Across all three models the long axis runs along
local X, with the narrow end at positive X.

| Profile | Launchers | Initial | Final |
| --- | --- | ---: | ---: |
| V3Rocket | V3 | 0.21 | 0.5 |
| DMisl | DRED, VLAD | 0 | 0.5 |
| CMisl | BSUB | 1 | 1 |

OpenYR interprets one as a quarter turn above horizontal (#1423).
Both values must be in the range zero to one. A missing or invalid
pair leaves the previous pose and anchor intact. Lift uses the same
easing as altitude. Over the first altitude of horizontal travel, capped
at half the visible path, the pitch blends into the tangent of the
flight path. The path adds a quadratic arc to a straight line between
the launch and destination heights (#1428).

For progress `p`, horizontal length `L`, configured altitude `h` and
endpoint rise `r`, the slope is `(r - 2hp) / L`. Convert the rise from
15 native pixels per level to leptons using the projected lift of one
vertical lepton. Intermediate terrain affects the ground anchor only.
The angle is an estimate for a straight flight. Turns still use the
current position and remaining distance.

In a side view with four levels between endpoints, the earlier pitch
was -11 degrees in both directions at step 22. The revised pitch was
+11 degrees uphill and -30 downhill. After the launch turn, 207 samples
across uphill, downhill and level flights came within half a degree of
the path measured from neighbouring display positions. All three hit
on step 36. The four installed launcher profiles also passed checks
with each endpoint raised separately and a ridge between them.

When a target disappears, the display keeps its last observed position
while at least one incoming shot remains in view (#1426). Shots towards
the same target share the observation. The effect history can save up
to 64 such positions. Seeing the target again replaces the estimate.
Losing sight of the last inbound shot discards it. Older saves without
observations still load.

The display predicts motion towards that position and holds at the
current step if the next point would be outside sight. The simulation
continues to track the actual target. A turn behind fog can therefore
change the next observed step, but cannot steer an intermediate frame.
Without an observed destination the display can still use the launch
bearing or an unambiguous visible trail segment for direction.

If a visible step passes the last observed destination, another step
towards it would reverse at least one axis (#1430). The renderer repeats
the last observed displacement for fractional frames. It uses only
unambiguous movement events with both endpoints visible and matches
each step by launcher, weapon and endpoint. A second shot in the same
volley can still be approaching. The effect history can save up to 32
such legs by projectile index and previous position. Older saves have
no legs. A new observation or a sight gap ends the estimate.

In the retreat test the missile passes the old position on step 43 and
the target reappears on step 58. The old prediction moved backwards by
up to 27 leptons along X. All 320 samples of the two missile profiles,
trailed rocket and shell now hold or move forward. The earlier position
still supplies a range estimate for the arc.

In an authored test the spotter disappears at step 28. Previously the
missile snapped upright. With the two-level rise included it continues
from -13 to -15 degrees and reaches -36 degrees on step 43. All 42
sampled poses agree with the visible-target control and damage still
arrives on step 44.

The renderer rotates each limb and its translation before lighting
and camera projection. The pose cache includes pitch in whole degrees.
To locate the nose, it projects the model's forward axis and finds the
foremost voxel centres along that axis, including depth (#1424). Their
mean screen position gives the tip displacement. At launch the firing
point anchors the body. The visible fraction travelled shifts the anchor
towards the nose so the tip reaches the destination on arrival. The
renderer uses model geometry for this distance. The meaning of the
separate `BodyLength` field, angle units and turn rates still need
independent measurements.

The authored 32-unit test body loses its launcher on step 1. On step
43 the rightmost red tip pixel used to reach x=491, past the target
at x=436. With pitch and nose alignment it reaches x=430. Damage still
arrives on step 44. A separate fractional sample at the end of a
shorter flight checks the impact point before the damage tick.

## Missile height when a target returns

If the target moves out of sight, replacing the range and elevation
together can change the height at a single map position (#1431).
On return, the renderer immediately steers towards the visible target.
It samples both arcs at the same position and blends the firing offset,
pitch and nose displacement. The blend uses `t * t * (3 - 2 * t)` over
six ticks, shortened when the visible distance and current motion put
impact closer. Six ticks is a display estimate.

The renderer matches a visible missile across a step by its target,
origin and unambiguous movement event. A new shot cannot inherit a blend
just by sharing a target. Losing the missile ends the blend. Saves can
carry the old aim and elapsed ticks by projectile index in `arcs`.
Previous steps and arcs share the 32-record limit, with steps first.

In the pursuit test, the height change from step 57.75 to step 58
fell from 3.43 to 0.24 native pixels. At the same map position either
side of the visibility update the change was zero in all five moving
cases. The longest retreat also crossed a nine-tick gap in coverage.
The missile stayed hidden throughout the gap.

## Bursts of travelling rounds

The installed rules specify `Burst=2` on eight ordinary projectile slots
across five types (#1437). These are both APOC slots, FV primary and
numbered slots 1 and 17, and the primary weapons of BPLN, BSUB and
CAOUTP. This is a count of configured slots. The simulation test fires
the empty and occupied FV using their own selected weapon, and exercises
the APOC and BPLN primaries in a controlled ground fixture. It does not
establish air targeting or building orders.

OpenYR releases one travelling round per tick and counts the full reload
from the last release. The interval within a burst is provisional.
The next round requires the same target and slot, a valid firing order
and a fresh range check. Even rounds use the alternate firing point.
Each round has its own movement, trail, firing event and impact. In the
authored scene the two hits land on steps 15 and 16 even after the
shooter is removed. A four-round test fires on steps 0, 1, 2 and 3,
then starts the next burst at step 12 with a nine-tick reload.

An occupied neutral building can lose its occupants after the firing
phase (#1596). When the attacker drops the target, it cancels any
unfired rounds in the same tick. In the authored test, the second
round launches on tick 5 just before the first reduces the building
from 100 to 25 hit points. A save on that tick keeps the second round
in flight and nine ticks of reload. The second hit lands on tick 6.
At 26 hit points the occupants stay inside and the attack continues.
A building owned by a player remains a target even after evacuation.

Fresh matches store the counts by kind and slot, separately from art
identifiers. Pending rounds save the target, slot and number fired.
Saves without the table keep the old single-shot behaviour. Counts
outside 2 to 255, instant weapons and repair tools do not queue rounds.
Spawned missiles still use their own racks.

## Ground damage from travelling rounds

The installed rules give the missile payload its own warhead. For example,
the V3 payload has a one-cell radius and keeps a quarter of its damage at
the edge. The launch order alone does not describe that blast. The loaded
FV also needs the weapon selected by its passenger.

In new matches OpenYR stores a blast profile for each damaging travelling
weapon with a positive `CellSpread` of up to 256 cells (#1441). The shot
keeps its firing slot even after the launcher disappears. A garrison uses
the occupant's scaled weapon. Old saves without profiles keep direct hits
only. The `Rocker` flag controls vehicle motion independently of damage.

At contact the direct target takes the original hit once. For each other
living ground unit or ship, including friendlies, OpenYR checks the squared
distance from its current position to the impact. A building contributes
only its nearest occupied cell centre. Aircraft and contained units are
excluded. Air hits do not trigger a ground blast.

Inside the circle, OpenYR applies each target's armour multiplier and then
interpolates linearly from full damage to `PercentAtMax`. This fraction
defaults to zero and is clamped to the interval from zero to one. The
integer square root rounds distance down to whole leptons. The final
division rounds positive damage down. These choices, friendly fire and
the footprint rule still need independent measurement (#19).

`cargo test -p yr-sim --test retail -- retail_blast_edges --nocapture`
checks ten firing cases on armour index 4 after destroying the launcher
and restoring the flight. V3 deals 140 on contact and 35 at 256 leptons.
DRED and VLAD deal 240 and 60, BSUB 160 and 40, at 384 leptons. In each
case the next lepton is outside. The authored two-cell test deals 80,
50, 20 and zero damage at successive whole cells with either delivery
method. See #1450 below for instant flak. Secondary explosions on death
remain separate.

## Paired releases

The installed profiles in the repeated fire test have three launchers
with both two slots and a two-shot burst (#1404). DRED, VLAD and BSUB
specify SpawnsNumber 2, Burst 2, SpawnRegenRate 80 and SpawnReloadRate 0.
V3 has a single slot, no burst and a regeneration interval of 400.
The earlier implementation applied only the weapon interval. It launched
the naval shots at ticks 1 and 51, and the single shot at 1, 151 and
301 when the launcher stayed alive.

OpenYR releases at most one shot per firing phase. A paired launcher
uses SpawnReloadRate as the gap, with zero allowing the next tick. The
normal weapon timer restarts after each release. Only the second shot
on the same target can bypass it. Each slot starts its own regeneration
timer on release. With the target nine cells away, the naval launches
now occur at ticks 1, 2, 81 and 82, and the single launches at 1 and 401.
These are engine measurements. Since #1850 a new match puts 20 ticks between
the two, as [the spawn interval](rules.md#spawned-missiles) says, so they occur
at ticks 1, 21, 81 and 101. The start of regeneration still needs independent
calibration.

If evacuation ends an attack, the launcher drops the reserved second
release even when another order names the same building (#1597). In
the authored test, the first missile launches on tick 4. An unrelated
hit leaves the building at either 25 or 26 HP. After another attack
order on tick 5, only the occupied building at 26 HP draws the second
missile on tick 8. The first missile reaches either building on tick 20.

For the second muzzle and missile, apply SecondSpawnOffset in model
coordinates before projection. BSUB specifies a shift of -70 on its
forward axis. In the absence of that setting, the renderer mirrors the
lateral axis of the first point. That symmetry is provisional. Damage
and visibility continue to use the ground position.

## Minimum firing distance

The installed launcher test (#1406) reads MinimumRange from the selected
weapon. It records five cells for V3 and eight for DRED, VLAD and the
land weapon on BSUB. Each test issues three orders on level ground. One
cell inside the limit, the unit holds fire. At the limit and one cell
beyond it, the first missile leaves on the order tick. The primary
torpedo on water has its own limits.

OpenYR compares squared distances in leptons at the inner edge and
retains the existing distance check at the outer edge. A close order
leaves an existing order intact. If a target moves too close, the unit
drops the attack on its next acquisition pass. A check after movement
also prevents a release on that same tick. Missiles already in flight
continue. The exact inner rounding and response to a closing target
still need independent observation.

## Air and ground targets

OpenYR reads `AA` and `AG` from the projectile for the selected firing
slot (#1443). For a defined projectile the defaults are ground enabled
and air disabled. Those defaults are a working interpretation. A unit
using flying locomotion counts as an air target. Buildings and other
units, including ships, count as ground targets. Landed aircraft and
changes of altitude are outside this test.

The installed scan visits 559 types and tries an aircraft order for 109
types with a resolved, positive-damage primary. Five switch from a
ground primary to a dedicated air-only secondary.

| Type | Secondary | Projectile |
| --- | --- | --- |
| APOC | MammothTusk | AAHeatSeeker |
| FLAKT | FlakGuyAAGun | FlakProj |
| HTK | FlakTrackAAGun | FlakProj |
| HYD | FlakWeapon | FlakProj |
| YTNK | AAGattling | Invisible4 |

The attack cursor, automatic defence, AI, pursuit and firing use the
same slot permissions. A numbered gunner, a deployed soldier or a
building occupant keeps its own weapon. An air-capable secondary that
also targets ground does not give an undeployed soldier a free switch.
Older saves without permissions keep their previous selection rules.

`cargo test -p yr-sim --test retail -- retail_air_selection --nocapture`
checks the orders at three cells. These are controlled weapon checks,
including building weapons on a test unit. They do not establish that a
building can acquire targets by itself.

`cargo test -p yr-app --bin openyr -- particles::air --nocapture` checks
both releases and their sound cues on an installed map. APOC fires
MammothTusk against the flying target and 120mmx against the ground
target. The authored test changes only the target's movement class.
It compares both simulations and frames after reloading between shots.

## Travelling weapons on buildings (#1449)

The installed rules have 15 buildings with a primary weapon. Three
resolve to ordinary travelling shots. These sites use the same slot
permissions, bursts, damage and impact effects as mobile shooters.
The owner must supply enough power when the building has `Powered=yes`.
A drain alone does not establish that requirement.

| Site | Primary | Permitted targets | Rounds | Reload ticks | Needs power |
| --- | --- | --- | --- | --- | --- |
| NASAM | RedEye2 | Air | 1 | 55 | Yes |
| CAOUTP | HoverMissile | Air and ground | 2 | 50 | No |
| GTGCAN | GrandCannonWeapon | Ground | 1 | 120 | Yes |

An owned site guards against visible hostile units. Distance is measured
from the footprint, with ties resolved by ID. An explicit order can also
target a hostile building. A burst keeps its target and checks eligibility
again before each shot. The second shot uses the alternate firing point.
Damage is resolved from the projectile even after the site is gone.

A save keeps the resolved weapons, remaining reload, bearing, manual
target and any pending burst. A match without the table continues with
the old behaviour. Rebuilding the effect history restores the firing
point without playing the launch sound again.

Run `cargo test -p yr-sim --test retail -- retail_travelling_defences`
to check both target classes on all three sites. Run
`cargo test -p yr-app --bin openyr -- particles::defence` for the
installed anti-air shot on XMP29U2 and authored burst, power and reload
scenes. The tests place real building entities on controlled terrain.
They do not measure original acquisition priority, turret rotation,
shell arcs or burst timing. Spawned launchers on buildings and special
tower abilities are outside this path.

## Instant building guns and anti-air flak (#1450)

Twelve of the 15 building primaries specify `Inviso=yes` in the installed
projectile section. Three have a warhead with `Bullets=yes`. One has
`FlakScatter=yes`, `AA=yes` and `AG=no` on its projectile. Seven carry
`IsLaser=yes` or `IsElectricBolt=yes` on the weapon, and five of those are
civilian monuments. The last is [mind control](rules.md#mind-control-964). OpenYR
enables the first four guns and the two beams that are not on monuments,
for new matches. A zero speed alone does not qualify.

| Site | Primary | Target | Reload ticks | Needs power | Report |
| --- | --- | --- | --- | --- | --- |
| GAPILL | Vulcan2 | Ground | 26 | No | PillboxAttack |
| NALASR | Vulcan | Ground | 26 | Yes | SentryGunAttack |
| YAREFN | 20mmRapid | Ground | 20 | No | WarMinerAttack |
| NAFLAK | FlakWeapon | Air | 20 | Yes | FlakCannonAttack |
| TESLA | CoilBolt | Ground | 80 | Yes | TeslaCoilAttack |
| ATESLA | PrismShot | Ground | 45 | Yes | PrismTowerAttack |

The firing point and impact appear on the same tick. There is no flight,
line trail or pending second round. A save retains the reload interval
and any explicit target. Earlier saves retain their original gun tables.

`CoilBolt` deals 200 damage before armour at seven cells. `PrismShot`
deals 120 at eight cells, and the `PrismWarhead` verses double that
against armour class none, so the installed test sees 240 on an
unarmoured tank. Neither projectile allows air targets, so neither site
fires at aircraft. The `Electric` and `PrismWarhead` warheads declare no
`CellSpread` in the installed rules, so a beam hit has no area damage
and no friendly spread. A mod that adds `CellSpread` to a beam warhead
gets no splash yet, the same as for other bullets that hit at once. The electrocution death clip for
`InfDeath=5` already follows the lethal weapon, so a fatal `CoilBolt`
hit uses it through the existing route.

Each shot draws its beam, as "Weapon beams" below describes.

In a new match a Tesla Trooper ordered to attack its own Tesla Coil
charges it instead of hurting it. The trooper fires its secondary weapon
at the coil on its reload while it is in reach, and the coil counts it
as a donor for as long as the order holds in reach. One donor charges a
powered coil, so it fires its secondary weapon. Two donors keep an
unpowered coil working with its ordinary bolt, and three charge it even
without power. This follows the `ElectricAssault` warhead page, which
gives one trooper for a working coil and two for a coil without power,
over the passing count of two on the `IsElectricBolt` page, and it
matches the three trooper step described for an unpowered charged coil.
When the troopers stop, die or leave, the coil returns to its ordinary
bolt or to silence on the next tick, because the charge holds no timer
of its own. That is the simplest choice here, and how long a charge
lingers in the original game has not been measured. An enemy trooper
attacking the coil still hurts it with its ordinary weapon. The player
gives the order by selecting troopers and clicking the coil, which shows
the ordinary attack cursor. The computer does not charge its coils yet.

The installed `AssaultBolt` reaches 1.83 cells and the trooper's own
`ElectricBolt` 3, so a trooper with this order walks on until the shorter
weapon reaches the edge of the coil. A promoted trooper reloads faster
there too. One still on its way out of a barracks does not count. A charged
shot is the coil's second
weapon for its sound and its bolt as well, so the installed coil plays
`TeslaCoilSuper` and draws the bolt that `IsAlternateColor` asks for.

In a new match a firing Prism Tower borrows the shots of its neighbours.
The tower type comes from `PrismType` in `[General]`, and the reach of a
borrowed shot is the range of that type's secondary weapon. A helper is a
live tower of the same type and owner inside that reach, with no reload
left and no round still owed. Power is shared by all structures of an
owner, so a tower that can fire has helpers with power. Helpers are picked
nearest first, with ties by building id, and at most `PrismSupportMax`
help. Each helper draws its support beam to the firing tower before the
firing tower shoots, and it cannot fire for `PrismSupportDelay` ticks.
The shot deals the firing weapon's damage times one plus the number of
helpers times `PrismSupportModifier`, in exact decimal arithmetic that
stops at the most damage a save can hold. Two towers that fire on the same tick do
not share a helper, because the first tower to fire delays every helper
it took, and a delayed tower cannot fire, so helpers never chain. A
helper with an order of its own keeps the order and fires on it once its
delay runs out. A tower being repaired still helps, because repair does
not switch a defence gun off in this engine. Own buildings need no sight
to help. What the original game does about a helper with a target of its
own, and whether it waits for helpers before firing, has not been
measured.

Helping can cost damage. A tower that could have fired at something of its
own lends its shot all the same. With two installed towers 6 cells apart,
one aiming at armour that takes 50% of the shot and the other at a target
that takes 200%, 600 ticks dealt 2,100 damage instead of 4,200, because the
first tower took every shot of the second.

All reloads are counted down before any tower fires, so towers that fired
or helped on one tick are ready together again. With the installed delay
equal to the installed reload, three towers in reach of one target fire one
shot with two helpers every 45 ticks. Counting down tower by tower instead
made helpers ready a tick before or after their leader, depending on their
ids, and after the first volley each fired for itself.

A support beam ends `PrismSupportHeight` above the foot of the firing
tower, 420 leptons as installed, which its comment in the rules calls the
height above the target building.
[ModEnc on the support beam](https://modenc.renegadeprojects.com/PrismSupportBeam)
names the tower's `PrimaryFireFLH` instead, which is 378 leptons up. The
installed art has no `SecondaryFireFLH`, so the beam leaves the helper at its
`PrimaryFireFLH`. That is a choice. The beam stays for the `LaserDuration` of
the support weapon. `PrismSupportDuration` has the same installed value, 15.

In a new match a building whose `ARTMD.INI` section sets
`IsAnimDelayedFire=yes` holds its shot for `DelayedFireDelay` ticks
before firing (#1835). Only `ATESLA` (`GAPRIS`) and `TESLA` (`NATSLA`)
declare these flags in the installed art, both with `DelayedFireDelay=28`.
[ModEnc on IsAnimDelayedFire](https://modenc.renegadeprojects.com/IsAnimDelayedFire)
says the flag plays `SpecialAnim` before the building fires and takes
`ActiveAnim` away until it has, once before each burst, and
[ModEnc on DelayedFireDelay](https://modenc.renegadeprojects.com/DelayedFireDelay)
gives the hold length in game frames.

The installed `SpecialAnim` sections are `GAPRIS_A` (`GAPRIS_AD` damaged)
for `ATESLA` and `NATSLA_B` (`NATSLA_BD` damaged) for `TESLA`. Each uses
`Start=0`, `End=9` (or `Start=10`, `End=19` when damaged), `Rate=300` and
`Normalized=no`, with `Report=PrismTowerPowerUp` and
`Report=TeslaCoilPowerUp`. On their 20-body-frame sheets the damaged
sections (`Start=10`) already spanned the last ten frames without reading
`End`, while the intact sections (`Start=0`, `End=9`) need `End` read as
an inclusive last frame so they stop at frame 10 instead of running into
the damaged half. Only delayed-fire `SpecialAnim` clips read `End` as an
inclusive last frame, leaving every other building animation clip on the
`LoopEnd`/sheet-end rule unchanged. At three ticks per frame, ten frames
last 30 ticks, so the shot leaves two ticks before the wind-up clip ends.
`ActiveAnim` (the first active layer) and both `IdleAnim` layers stay
hidden for the clip's length and return once it finishes, while
`ActiveAnimTwo` through `ActiveAnimFour` keep running. The wind-up
`Report` plays once spatially when the site is in sight. A save made during the
final two ticks restores the remaining layers without another report (#1844).

Several timing and edge-case details have not been measured against the
original game and are explicit choices here:

- Reload counts from the shot, as for every other weapon in the engine. A
  Tesla Coil (reload 80) therefore fires every 108 ticks and a Prism Tower
  (reload 45) every 73 ticks. The other choice, counting reload from the
  start of the wind-up, would fire every 80 and 45 ticks respectively.
- The building keeps its chosen target for the whole wind-up. If its only
  target dies, leaves range, goes out of sight or stops being an enemy,
  the wind-up ends immediately with nothing fired and no reload. If
  another valid target remains in range when the locked target is lost,
  the wind-up continues and switches to the best remaining target so
  targets coming and going cannot keep the site silent indefinitely.
- Power loss, sale, capture, destruction and a stop order end the wind-up.
- A manual attack order on another target in range keeps the elapsed
  wind-up time and changes the target.
- Helping Prism Towers do not wind up. A tower winding up for a target of
  its own may still help a firing tower, then waits `PrismSupportDelay`
  and starts its wind-up again, keeping grouped towers in lockstep across
  volleys.
- A Tesla Coil selects its normal or charged weapon when the shot fires,
  not when the wind-up begins.

Whether the original game counts reload from the wind-up or the shot,
what it does when a target disappears halfway through a wind-up, whether
helping towers wind up and when their beams start, and how mid-wind-up
trooper charging behaves all still need measurement against the original
game.

The Paris Tower (`CAPARS01`, `EiffelBolt`), the Mayan pyramids
(`MAYAN` and `CAMEX01`, `MayanPrism`) and the Easter Island statues
(`CAEAST01` and `CAEAST02`, `PrismShot`) also name beam weapons. They
stay silent whoever owns them. Guns belong to a building type, and a type
gets no beam gun when it has a negative tech level and names no `Owner`.
All five of these do. A Tesla Coil that a map bans with a negative tech
level still names its owners, so it keeps firing when the map places one.
That is the smaller change. What the original game does with a neutral, captured or
player given monument has not been measured, so enabling 1,000 and
2,000 damage monument guns on a guess would have risked a much larger
behaviour change than the two player defences this slice set out to fix.

A computer owned coil or tower fires through the same phase as a player
owned one, so a placed computer base defends itself. In new matches the
computer also builds them (#1813), as [Base defences](ai.md#base-defences)
explains. The attack team quarry list already counted both sites as defences
through `BaseNormal=no`.

Instant anti-air flak applies the distance rule above to other flying
units, including friendlies. It skips ground units and buildings. Against
armour index 4, NAFLAK and HYD deal 40 directly and 4 at one cell. HTK
deals 35 and 3. FLAKT deals 16 and 3. The travelling ground flak round
uses its own ground profile. The simulation centres the burst on the
target. Scatter, vertical distance and friendly fire need measurement.

Run `cargo test -p yr-sim --test retail -- retail_instant_defences retail_mobile_flak`
for the installed targets and `cargo test -p yr-app --bin openyr -- particles::defence`
for the reports, power controls and frame comparisons across reload.

## Rocket and missile sources in the installed rules

The base rules list 65 infantry, 80 vehicles, 12 aircraft and 402 distinct
buildings. One building appears twice. Following primary, secondary,
numbered and elite weapons to their projectile and image, and launchers
to their spawned type, gives these groups (#1411).

| Source | Weapon or route |
| --- | --- |
| V3, DRED, VLAD and BSUB | Spawned missiles as described above. BSUB uses the secondary slot against land targets. |
| Guardian GI (GGI) | Deployed secondary MissileLauncher. Its IFVMode 16 selects weapon 17 in FV. |
| IFV (FV) | HoverMissile on the primary and weapon 1. CRMissileLauncher on weapon 17. |
| Apocalypse (APOC) and Aegis (AEGIS) | MammothTusk secondary and Medusa primary for air targets. |
| Intruder (ORCA), Black Eagle (BEAG) and Soviet MiG (BPLN) | Maverick, Maverick2 and Maverick3. Boris designates the MiG strike. |
| Cargo plane (PDPLANE) | ParaDropWeapon uses a seeker. The slot alone does not establish a normal attack order. |
| Patriot (NASAM) and Tech Outpost (CAOUTP) | RedEye2 and HoverMissile. |

The Rocketeer (JUMPJET) lists 20mm. HORNET and ASW share line art for
bombs, depth charges and collision weapons. WEEDGUY has a cluster weapon
and a nuclear carrier at tech level -1. The nuclear silo uses a separate
superweapon. Shared art or a name containing "rocket" cannot identify
a normal guided attack. The table records configuration only. Elite,
mission and transport behaviour need separate runtime checks.

The installed test follows all registered firing slots across the 559
types. Seventeen types have a spawned missile or a projectile with a
line trail, including HORNET, ASW and WEEDGUY. With a fixed positive
test hit, only V3Launcher, ParaDropWeapon and HornetBombE produce nearby
motion in this group. The last two are a drop slot and an elite bomb.
This check does not establish which orders can fire those slots.

## Configured firing points

The installed rules map MTNK to the GTNK art section. Its
`PrimaryFireFLH` is `150,0,100`. GGI has a separate secondary point.
FV specifies `64,48,180` on both `Weapon1FLH` and `Weapon17FLH`. These
are field observations from RULESMD.INI and ARTMD.INI, not measurements
of a rendered frame. The app resolves the firing slot before looking up
its point. A primary with no point can use weapon one only when both
slots name the same weapon. Missing or invalid triples, including an
axis beyond 4096 leptons in magnitude, leave the pixels at ground level.
Occupied building windows keep their own offsets.

The renderer projects forward, lateral and vertical distances through
the model rotation at the recorded facing, using 256 leptons per cell.
A matching visible line begins at that flash. A frame-local copy joins
successive segments by tick, weapon, launcher ID and endpoint (#1413).
This keeps two shots on separate paths even if their centres coincide
after both launchers have been destroyed. The displacement fades
linearly with distance travelled, including the remaining distance to a
visible target. The line tip and body share one offset and impact has
none. The first visible segment records the slot and facing. When it
fades, the next segment inherits those fields and the accumulated path
length only if the join is unique. A gap in sight breaks the chain.

Bodies without a line use the same displacement (#1417). For each
visible step, match the shooter, weapon and start position. Carry the
launch slot, facing and cumulative distance to the surviving body at
the endpoint. Discard the record on a sight gap or ambiguous join.
The current display sample adds only the distance travelled since the
last tick. The current or last observed destination supplies the
remaining distance. Without either, the offset is zero. Separate
spawned missiles still use their lift and descent profile.

The installed test resolves the primary weapons of MTNK, HTNK, APOC,
TNKD, LTNK, ROBO, HTK, HYD, DEST, CDEST and HOWI. It checks projectile
art, absence of a line and the first displacement in eight directions.
In a controlled paired flight, the same shot with and without a line
stays aligned through a turn, loss of the shooter and reload. The
simulation still controls the hit on tick 42.

At eight cells a 120-lepton step needs 18 ticks. The GGI secondary and
the occupied FV still have eight leptons to travel at the end of step
17, when the first segment has already faded. The installed tests check
the remaining displacement on both weapons and hide the GGI shot when
it leaves sight. The longer authored flight also turns after launch,
loses the shooter and resumes from a save after the first fade.

This estimate does not model the turret pivot, a ballistic arc or
changes of stance. Lateral sign and original flight height remain open.

## Aim after movement

OpenYR chooses a target before movement and checks range again when
firing. A fixed gun takes the bearing between the two positions used by
that second check (#1565). If they coincide it keeps the last heading.
An independent turret still turns separately. Matches using legacy
movement kernels keep the earlier fixed heading.

In the authored test a target moves from (20, 16) to (20, 17) on tick 3.
The defender at (17, 17) fires due east. The old hull still pointed at
heading 48 even though the first step went 72 leptons along positive x.
Its trail kept that launch offset after the hull caught up. At heading
64 the fixed gun matches the east-facing turret through the hit on tick
13 and the target's reaction on tick 14. Both tests use the same target
motion because the visible path also depends on its previous position.
This checks internal consistency. The original game's tracking rate and
firing point remain unmeasured.

## Display frames between flight steps

When a fixed gun changes aim and fires in the same tick, the first
redraw uses the firing heading (#1563). Position still follows the
movement clock. A separate turret takes the firing bearing without
turning the hull. Tracking between shots still uses fractional headings.

In the authored test a west-facing vehicle fires east on tick 3. Its
frame and click map match an east-facing start at all five release
samples. The line starts at the configured firing point. The round
travels five cells at 72 leptons per tick, including its first step on
release. Both weapon mounts hit on tick 20, deduct 80 health and rock
the target by tick 21. A save on tick 3 preserves this sequence. This
checks OpenYR's handling of its own firing events. Absolute muzzle
positions and original firing timing remain unmeasured.

A separate turret can point along the hull at the end of a turn
(#1569). Ask the simulation which vehicles have independent aim.
Only share the hull transform when the barrel and hull headings agree
at both ends of the displayed interval.

On tick 3 of the authored test the vehicle turns from heading 60 to 64
and advances 32 leptons into range. At quarter intervals the moving
hull displays 60, 60, 64, 64 and 64, with the turret at 64 throughout.
The previous first redraw jumped to 64 and differed from a parked
control by 916 pixels and 136 click targets. The test also checks the
reverse approach and both directions into heading zero. A separate
rocket travels four cells, hits on tick 17 and rocks the target by
tick 18. The comparison checks OpenYR steering. The original game's
turret speed remains unmeasured. A structure's gun turns
[at `ROT`](rules.md#structure-guns-that-turn-before-they-fire) in a new match,
and so does [that of a vehicle](rules.md#vehicle-guns-that-turn-before-they-fire).
A turret that moves on its own is drawn at 64 headings, and so is a hull that
turns under it, because each pair has its own picture. Alone, the hull keeps
all 256. An authored test follows a gun from 32 the short way to 192 at
quarters of a tick, with the hull and with a turret, through a shot, a load
and the way back.

The desktop compositor samples a visible shot on the same fractional
clock as unit movement (#1397). It adds a fraction of the current homing
step to the projectile's saved position, rounded to the nearest lepton.
This step is already limited by the remaining distance. A moving target
can change direction before the next tick, so the next authoritative
position replaces the estimate. If the sample or step endpoint leaves
sight, the body stays at its last visible simulation position for that
interval. The renderer skips a shot whose current position is hidden.

Ordinary projectiles already move once on the firing tick (#1463).
A surviving shot starts at its observed firing point. Advancing twice
in that first display interval caused a lurch. For example, a four-cell
Aegis shot at a stationary target moved 125.8 native pixels and then 8.4.
Spreading the travel over both intervals gives 67.1 pixels each (#1465).

A vehicle can finish moving into range and fire on the same tick (#1567).
In the authored test it drives east by a quarter of a cell on tick 3.
At the first redraw the flash and shot used to appear 7.5 native pixels
right and 3.75 down from the displayed mount. The east ramp cancels
the vertical difference. The control fires from the parked endpoint.

For the release tick, project the difference between the visible gun
and its recorded firing position, including the terrain lift. Apply it
to the first ordinary round and its whole visible line. The displacement
reaches zero at the tick boundary. A line that already reached its
target moves only at the firing end. A hidden gun or a restored session
without a previous pose uses the recorded origin. This checks the
renderer against its own vehicle pose. Original release timing and
missile lift remain unmeasured.

A blast can leave the barrel tilted when the vehicle fires back (#1579).
Sample the map-axis lean at the start of the firing tick. Rotate the
configured mount around the same ground anchor as the barrel, using
the weapon heading even when the hull faces elsewhere. The flash,
ordinary round and line share this point. A later swing cannot steer
a released shot. Losing sight of the shot breaks the path.

In the authored fixture a hit on tick 16 leaves the east-facing gun
leaning east by 44/256 radians on tick 18. For a mount 150 leptons
forward and 80 high, the rotated coordinates are
`(150 cos(a) + 80 sin(a), 80 cos(a) - 150 sin(a))`, where `a = 44/256`.
That projects to (18.923, 1.831) native pixels. The old level mount
gave (17.578, -2.693). The stationary target takes 80 damage on
tick 32 in both cases. This checks the internal rotation. Original
blast strength and the firing phase remain unmeasured.

Predict the remaining steps on a copy of the projectile, using the
visible aim. Share the last partial step across the display intervals.
For example, if the simulation travels 80, 80 and 20 leptons, the
two display intervals each cover 90. If the shot needs more than 16
intervals, catch up over the first eight and resume ordinary sampling.

A change of course can put contact outside that window (#1467). Keep the
last visible movements of the target. Estimate contact time
by continuing the observed movement on a copy. When the forecast changes,
draw from the last predicted endpoint to the new one, even if one of
them is already at cruising speed. Interpolate the range used for muzzle
displacement as well. A sight gap, teleport or reload clears the track.

Only the current visible aim supplies the heading. If a closing target
is one step from contact, finish at the pose where the impact will start.
For moving targets with more than a step left, share at least half a
step across the forecast to limit a surge if contact comes early. This
cannot anticipate a sudden stop or a new order.

Reaching the current aim can be a tick early when the target retreats
(#1468). Check whether the same homing step would reach the target if
its visible motion continued. Early in the launch, leave half the visible
distance for the next interval if the shot would miss. Use the last two
strides to distinguish a short move into a cell centre from slower travel.
Retain one extra pose to repeat that estimate at the start of the next
interval.

In the three-cell test with weapon speed 70, the target starts moving
at 48 leptons per tick after launch. The three display intervals went
from 384, 429 and 47 leptons to 384, 302 and 173. Damage stays on step
three. If the target stops on step two, the last flight sample can end
short. The final trail covers the remaining distance on the damage
tick. In five such cases the last body position fell within 0.054
native pixels of that segment (#1471).

On a long pursuit, a short stride into a cell centre can bring contact
inside the 16-step forecast for one tick (#1473). After the first eight
steps, check how far a retreating target would get if it continued its
last full stride. If that puts it beyond the remaining flight budget,
keep cruising towards the visible target. This changes only the distance
drawn. It does not read the target's next order.

In the eight-cell test at speed 40, intervals 9 to 11 covered 160, 50
and 269 leptons before the change. Each now covers about 160. At speed
20 from three cells the same intervals went from 78, 27 and 132 to 78,
79 and 81. Damage still lands on steps 17 and 20 respectively.

From the last endpoint of the launch forecast, share the distance to
the projected target across two intervals (#1474). Keep the heading
towards the visible aim and stop at least one lepton short of it if the
target would escape this step. Using the same split for the last
forecast endpoint and the start of the next interval avoids a jump when
the firing cue expires.

When the remaining leg is shorter than the target's last stride, the
previous draw may already have held back. For a straight pursuit, the
previous projection was one rocket step plus the current leg away.
The distance held back is half the difference between the step and
the leg. Subtract it before splitting again. This estimate uses only
visible positions and can change when a unit turns.

In a three-cell pursuit at speed 20, the last two intervals covered 26
and 74 leptons. They now cover 50 each and the hit remains on step 20.
At six cells the cap keeps the rocket short of the visible target,
so the last two intervals cover 38 and 49 leptons.

Clip the last line to the body until it passes the saved position,
then extend the line for that draw only. A fading line carries the
distance of expired steps. Estimate its age from that distance and
the surviving step length. Without a matching mount, use the observed
ground anchor of a line with a firing cue. A live untrailed shell keeps
its most recent visible leg and age in memory. After loading, require a
unique firing pose that reproduces the saved position and path length
until a new leg arrives. Ambiguous paths use ordinary sampling. If a
restored shell age reaches its integer limit, later steps keep that age
and continue to use the cruising path (#1470).

A shot that hits on the firing tick has no surviving body. Spawned
missiles retain their separate lift and motor sequence. Only completed
steps enter the trail history. Pause retains the last displayed
fraction. Headless tick renders, damage, impacts, trailer emissions
and the flight model are unchanged. Original timing remains unverified.

## Configured missile line trails

Retail `ARTMD.INI` resolves IFV `HoverMissile` through `AAHeatSeeker2` to
`[DRAGON]`. It explicitly declares `UseLineTrail=yes`,
`LineTrailColor=216,216,255` and `LineTrailColorDecrement=16`. Aegis `Medusa`
resolves through `MedusaProjectile` to `[MEDUSA]`, with color `208,208,208`
and decrement `12`. Both sections comment out their older `Trailer=`
smoke references. These observations come from the installed archives,
`RA2MD.MIX/LOCALMD.MIX` for art and `EXPANDMD01.MIX` for rules; they do not
establish original runtime trail semantics.

The initial native policy emits one segment per actual homing movement tick,
including the final segment to the authoritative impact position. A missing
target produces no segment. `Event::ProjectileMoved` retains the original
weapon identity, so neither shooter survival nor its current weapon is
required. Invisible, undefined, unknown or ambiguous sources have no guessed
trail. Settings require an explicit enabled flag, exactly three byte-valued
RGB components and a nonzero byte-valued decrement. Missing or malformed
optional settings disable only the trail.

Presentation retains at most 512 ordinary segments, dropping the oldest first.
A segment carrying two missile offsets uses two slots (#1455). At age
`t`, each RGB component is reduced by `t * decrement`, saturating at zero;
all-black segments expire. Thus DRAGON expires at age 16 and MEDUSA at age
18 under this provisional one-decrement-per-sim-tick policy. Checked ages
reject future segments after clock replacement. Draws never advance the
clock or consume RNG. Loading restores each segment at its original
age using the weapon key. The next flight step adds a new segment
without replaying the previous movement (#1220).

For a spawned missile with a configured line, record the missile's display
offsets at both ends of each visible movement. Sample the same position
as the body between ticks. At contact the last endpoint returns to ground
level. Two shots from the same launcher at the same point with conflicting
offsets have no unique continuation, so skip the ambiguous segment. A turn,
a fading segment or loss of the launcher cannot reshape earlier steps.

The optional third field of the saved emission holds both offsets in
native pixels. The reader checks the bounds and the shared segment budget
before restoring them. Ground lines keep their previous encoding. The
authored test combines lift and a line. The installed V3ROCKET, DMISL
and BSUBMISL art entries have no `UseLineTrail` setting.

Each short segment joins world painter order at its midpoint, precedes its
missile at an equal depth and projects both endpoints using terrain lift.
The line uses the same precise camera origin as terrain and unit anchors
(#1496). At tick 3 in the authored compositor fixture, a fractional pan
clears the lower of two covered rows and keeps all 180 pixels in the upper
row. The camera's rounded position and the match snapshot bytes stay equal.
The raster is one native world pixel wide, follows camera zoom/scale, clips
to the world viewport and adds faded RGB with saturation while preserving
alpha. The native midpoint depth, raster width, additive blending and fade
cadence are deliberate provisional policies. Original join/compositing,
launch offsets, height, trajectories, exact foreground clipping and timing
still need original-game observation in #102. Long segments are not split
at foreground footprints; baked map objects retain the existing limitation.
This does not add `Trailer=` particle art or voxel projectile trails.

Synthetic tests cover invalid colors/decrements, extreme ages, history
bounds and clipped raster writes. Retail tests check both configured styles,
actual movement and arrival after shooter loss, turns, no-provenance paths,
expiry, foreground-building occlusion, complete save bytes and hash invariance.
The controlled EB1 fixture restores the same shooterless flight twice with fresh sprite banks, compares
all 32 continuation frames and records trail-hidden comparisons at ticks
3, 6, 9, 12, 16, 22 and 34. The final segment arrives at tick 8; all trails
are gone at tick 24. These comparisons exercise the shared native compositor
without claiming original-game visual parity.

```sh
cargo test -p yr-render line_trail -- --nocapture
OPENYR_TRAIL_PROOF=/tmp/openyr-line-trails cargo test -p yr-app line_trail -- --nocapture
cargo test -p yr-sim flight_segments -- --nocapture
```

## Verification

Seven app effect tests use the shared app test install lookup (#488).
`OPENYR_GAMEDIR` selects the retail install and an invalid override fails
before any effect checks run. Missing required assets also fail. The default
home install remains optional when the variable is unset.

Eight native app compositor checks use the same configured install policy
(#588). These cover native detail, foreground combat depth, infantry death,
damage smoke and four missile/trail scenarios. A missing override stops them
at the directory check. An empty configured directory reaches the fixture
loaders and fails for missing assets. The usual source-pixel, saved-flight and
encoded Session assertions run when the installation is present.

The six renderer projectile checks use the strict renderer test install lookup
(#590). Static, directional, animated and voxel bodies, line-trail colors
and trailer frames run from `OPENYR_GAMEDIR` when set. A missing directory
fails at lookup, while an empty configured directory fails when loading the
required art. The standard home install remains optional when the variable
is unset.

Synthetic tests reject oversized canvases/counts, invalid ranges/rates,
overflowing starts, invalid transparency and path-like image names. They
check one-shot expiry at extreme ticks, supported CLI scales and alpha
blending without treating translucent colored pixels as ground shadows.
Retail tests compare all 116 source frames to independently decoded indices
and `ANIM.PAL` bytes, exercise cache eviction, all GI directions, same-tick
fire/death retention, active-effect bounds and unchanged sim/save bytes.
Impact regressions use the same MTNK shooter/victim type with two different
fired weapons. After killing the shooter and restoring a saved flight, each
arrival selects its own weapon's art exactly once. A moving-target sim check
also verifies original delivered damage versus reduced health loss.

The app proof test renders old/default and native views plus an old view
zoomed to match native world magnification. The latter exposes lost terrain
detail without changing unit size. A controlled EB1 target then receives an
actual attack order and a destruction command, exercising shared event
routing and compositing rather than fabricated effect instances.
The AP proof actor is the American MTNK from the corrected setup (#124).
Selecting only by the shared GUNFIRE
muzzle sheet had picked HARV instead; its real impact is PIFFPIFF (#123).
The close-up uses 4x zoom, records launch and arrival separately, compares
visible/unknown-source flights at the same gameplay hash, and verifies
identical pixels after saving the flight and rebuilding the sprite bank.
Camera centering now uses the shared terrain-aware ground projection (#129),
so the cannon fixture no longer needs a private height compensation.

```sh
cargo test -p yr-render -p yr-app effects -- --nocapture
OPENYR_VISUAL_DUMP=/tmp/openyr-native-effects cargo test -p yr-app --bin openyr retail_native_detail_and_event_effect_proof -- --nocapture
cargo run --release -- <gamedir> EB1.MMX --frames /tmp/openyr-native-skirmish 300 900 1500 2400 3000
```

The combat-depth regression fires an actual retail MTNK `105mm` at a
one-health vehicle beside a Construction Yard, once behind it and once in
front. Sampled flight/clip ticks compare opaque foreground-building pixels
to both a combat-hidden baseline and the previous overlay composition. Live unit
coverage is excluded from this building-specific mask because those units
have their own world depth. This includes every nonzero body alpha, not only
opaque pixels: partially covered voxel edges also mix foreground unit color
into the baseline (#369). Rear/front overlap and the separate trail occlusion
checks must still exercise visible building pixels. The flight, muzzle, impact and destruction all
come from simulation events. A saved flight reconstructs with a fresh sprite
bank; repeated compositions preserve the hash and complete save bytes.
Building impacts also retain their own body coverage, and event-routing
checks preserve a foundation through destruction. Missing optional art never
produces a fallback diamond.

```sh
OPENYR_COMBAT_DEPTH_PROOF=/tmp/openyr-combat-depth cargo test -p yr-app --bin openyr retail_combat_art_respects -- --nocapture
```

The exports pair the fixed compositor with a reconstruction of the old overlay
at the same tick and hash, plus JSON receipts. They demonstrate native
occlusion; they do not establish original-game layer or timing parity.

All exports contain retail art and stay outside git. No original engine
source or instructions were used. These observations come from the user's
retail SHP, palette and INI data plus the native rendering path.

## Configured projectile trailer animations

Retail `ARTMD.INI` explicitly names the following `Trailer` clips. Its
projectile comment describes `SpawnDelay` as frames between spawns, with a
default of three. This is file evidence, not an original-game timing observation.

| Projectile image | Trailer | SpawnDelay | Clip size/frames | Rate | Alpha |
| --- | --- | --- | --- | --- | --- |
| DREDMISS | DURASMOKE | 2 | 22x20 / 20 | 450 | 127 |
| MISLCHEM | SMOKEY2 | absent (3) | 22x22 / 20 | absent | 127 |
| SUBT | BBBLELRG | absent (3) | 32x34 / 15 | 450 | 255 |

Smoke declares `Translucent=yes`; bubbles do not. The existing effect decoder
uses ANIM.PAL and centered canvases. All 55 source canvases and their alpha
values are covered by the source comparison. `Rate=450` holds each frame
for two ticks, and `SMOKEY2` advances once per tick. DRAGON and
MEDUSA comment out their older Trailer entries; their line trails remain
independent, without guessed smoke. An empty NKMSLDN Trailer also stays off.

The native policy emits a stationary clip at the vacated position of each
actual movement segment when `absolute_sim_tick % SpawnDelay == 0`. This
includes arrival movement on an eligible tick, excludes zero-length movement
and retains the fired weapon after shooter death. Emission uses no RNG and
never advances on redraw. Explicit names must be safe bounded asset names;
intervals must fit a positive u16. Missing or malformed optional art does not
hide the projectile, units or terrain. The existing 256-effect scene limit,
128-clip metadata limit and 64 decoded-frame cache also bound trailers.

Clips expire at ages 20 for SMOKEY2, 40 for DURASMOKE and 30 for BBBLELRG.
Past clips reset on load. Saved flights emit again on the same absolute tick
phase. Two fresh-cache restores reproduce each composed frame and the complete
save bytes through the last particle's expiry. Actual target movement turns
the longer flights. Particle-hidden comparisons isolate the new pixels at
identical simulation hashes.

DredCollision and ChemLauncher are legacy sections without installed techno
references, so the normal typed registry omits them. The smoke proof adds
only temporary map INI weapon references on retail EB1, leaving their weapon,
projectile and art settings unchanged. It uses an IFV actor with an explicit
weapon command. The SubTorpedo chain is already registered in retail rules;
its controlled land fixture demonstrates presentation, not naval gameplay.
Special launchers and voxel projectile bodies are not added by this slice.

Trailers join the existing ground-position effect painter order. Original
launch-relative emission phase, frame-to-tick mapping, drift, altitude,
anchors, lighting and exact layer/transparency semantics remain unverified in
#102. In particular, BBBLELRG's `Flat=yes` and `Layer=surface` do not yet get
an original surface-plane treatment beneath ships. Static baked map objects
also retain their existing interleaving limitation. Source-pixel agreement
does not establish original playback or compositing parity.

```sh
cargo test -p yr-render trailer -- --nocapture
OPENYR_PARTICLE_PROOF=/tmp/openyr-particle-trailers cargo test -p yr-app projectile_trailer -- --nocapture
```

The proof directory contains the temporary retail map, in-flight snapshots,
visible/hidden shared-compositor frames and tick/hash/particle receipts.
It contains EA artwork and stays outside git.

## Animated projectile bodies

Retail rules resolve four weapons to non-rotating projectile sheets with
more than one body frame. Each sheet carries its body frames in the first
half and an entirely empty second half, the same shadow-slot layout used
by infantry sheets. These are observations from the installed archives,
without original engine source inspection.

| Weapon | Projectile | Image | Canvas | Body frames | AnimPalette |
| --- | --- | --- | --- | --- | --- |
| CyCannon | ProtonBlast | TORPEDO | 9x9 | 3 | yes |
| Grenade | Lobbed | DISCUS | 8x5 | 7 | no |
| RPGTower | Lobbed2 | CANISTER | 9x8 | 15 | no |
| EMPulseWeapon | PulsPr | PULSBALL | 16x18 | 23 | yes |

The native renderer now accepts this layout for non-rotating bodies.
Odd counts, a body frame missing from the first half, any nonempty frame
in the second half, oversized canvases and voxel or animated-flagged art
remain unsupported and draw no guessed body. Sheets declaring
`AnimPalette=yes` decode with `ANIM.PAL`; the rest keep the theater unit
palette. Canvas-center anchors, cache bounds and world painter order are
unchanged from static bodies.

The frame cycles from the absolute simulation tick, one body frame per
tick, wrapping after the first-half count. This phase is reconstructible
after a load with no saved presentation state, no simulation change and
no RNG use, following the same policy as trailer emission. One frame per
tick is a provisional cadence. Original playback rate, launch-relative
phase, rotation, height and lighting remain unverified in #102.
Source-pixel agreement does not establish original playback parity.

CyCannon, RPGTower and EMPulseWeapon are not referenced by installed
technos, so the retail source test registers their unchanged chains on
existing technos. The controlled EB1 compositor fixture registers the
retail Grenade chain on an IFV through a temporary map override, destroys
the shooter in flight and compares visible and provenance-hidden frames
at identical hashes. Fresh-cache restores reproduce the frame at each
tick. Voxel projectile bodies remain unimplemented.

```sh
cargo test -p yr-render animated -- --nocapture
OPENYR_ANIMATED_PROJECTILE_PROOF=/tmp/openyr-animated-projectiles cargo test -p yr-app --bin openyr retail_animated_projectile -- --nocapture
```

## Voxel projectile bodies

Retail rules resolve two weapons to `Voxel=yes` projectile art. These
are observations from the installed archives, without original engine
source inspection.

| Weapon | Projectile | Image | Model |
| --- | --- | --- | --- |
| BlimpBomb, BlimpBombE | BlimpBombP | ZBOMB | ZBOMB.VXL/.HVA |
| SubTorpedo, BoomerTorpedo (plus Elite variants) | Torpedo | SUBT | SUBT.VXL/.HVA |

The native renderer now draws these through the shared voxel
projection used for vehicles, with three presentation differences.
Projectile bodies have no owner, so the palette remap range keeps its
authored colours instead of tinting toward a house. Facing follows the
projected flight step continuously, back-projected to a cell angle
with the same inversion as voxel unit octants; a stationary body faces
screen-down as a provisional policy. HVA poses follow the absolute
simulation tick through the existing per-part pose selection, so a
fresh cache after a load reconstructs the same sprite with no saved
presentation state.

Models and decoded sprites share the existing bounded caches (128
sources, 64 frames). A voxel body whose VXL does not parse draws
nothing, matching the optional-art policy for SHP bodies. Voxel
lighting remains the geometry-derived approximation used for
vehicles. Original facing, spin, altitude and lighting semantics
remain unverified in #102. Source-model agreement does not establish
original playback parity.

```sh
cargo test -p yr-render voxel -- --nocapture
```

## Projectile source-cache recovery (#432)

Projectile metadata now uses FIFO eviction, including missing and unsupported
sources, rather than rejecting every new source after the first 128 lookups.
This is a native retention policy, not an observed original-engine cache rule.
Evicting a source releases its decoded voxel model; SHP and voxel frame histories
keep their independent 64-entry bounds. Cache hits do not extend the FIFO.
Immutable asset/rules data lets evicted sources reconstruct without adding
simulation fields or consuming its RNG.

Authored static, 32-facing, three-frame animated and two-pose HVA fixtures check
three rounds of negative history and 150 valid sources per body class. Evicted
metadata, models and frames rebuild with identical RGBA, dimensions, anchors,
motion selection and absolute-tick clocks, including `u64::MAX`. Retail cannon,
DRAGON/MEDUSA, four animated SHP sheets and ZBOMB/SUBT source comparisons now
begin after 256 missing-source lookups. The shared native missile scenario also
exhausts missing history before comparing all eight in-flight compositions and
retaining fresh-cache save/load reconstruction after shooter loss. Complete
Session/save bytes stay unchanged. Original trajectories, timing, altitude and
lighting remain uncalibrated under #102.

```sh
cargo test -p yr-render projectiles -- --nocapture
cargo test -p yr-app --bin openyr retail_missiles_draw_from_saved_motion_after_shooter_loss -- --nocapture
```

## Damaged vehicle smoke (#405)

The installed RULESMD.INI explicitly labels `SmallGreySSys` as small smoke for
damaged units. MTNK and other vehicles reference it in `DamageParticleSystems`
after SparkSys. The system declares `BehavesLike=Smoke`, `Spawns=yes`,
`HoldsWhat=SmallGreySmoke`, `SpawnFrames=10` and `ParticleCap=7`. SmallGreySmoke
declares `Image=SGRYSMK1`, `Translucency=50`, `EndStateAI=20`,
`StateAIAdvance=4` and `DeleteOnStateLimit=yes`. The source sheet resolves from
RA2.MIX/CONQUER.MIX and has 20 frames on a 48x42 canvas; source index zero is transparent and other indices use
ANIM.PAL. The separate ARTMD.INI SGRYSMK1 animation has `Rate=500`; a particle
does not use that animation clock. Particle and animation cache keys remain
distinct even when their names or sheets match.

The initial native subset emits only for living VehicleTypes with an explicit
supported smoke-system reference and health at or below AudioVisual
`ConditionYellow`. The retail threshold is 50%; comparison uses widened exact
integer arithmetic. Missing/invalid thresholds, unsupported systems and absent
or malformed particle art disable this optional presentation. A type's first
supported smoke reference is used. Infantry, aircraft, structures and Spark
systems are excluded. No unspecified particle-system default is inferred.

Smoke behaviour at `0x62c344` steps the state when
`(stamp + MaxEC - lifetime) % (StateAIAdvance + (stamp & 1))` is 0, then
counts the remaining life down. An even stamp uses `StateAIAdvance` as
the divisor. The renderer uses that even divisor with residue 0: age 0
is the emission frame, and the first behaviour tick advances it. Odd
stamps, which add one to the divisor, are not drawn. A system still
emits on absolute ticks divisible by `ceil(SpawnFrames / 4)`. The
installed definition therefore emits every three ticks. SmallGreySmoke
(`StateAIAdvance=4`, `EndStateAI=20`) shows source frame 0 at age 0,
frame 1 at age 1, and frame 19 from age 73 until the clip ends at age
77. Spawn interval rounding, the inclusive health boundary and the
exclusive frame limit remain presentation policy. StartFrame defaults
to zero only in this bounded initial subset.

Each puff retains the unit's authoritative subcell world position at emission,
with terrain height and ordinary world painter order. Movement leaves emitted
puffs behind. A native vertical lift of `8 + age` source pixels makes the smoke
rise, independent of zoom and map downscaling. Original Velocity/Deacc,
SpawnRadius, wind, MaxEC, spawn cutoffs, DamageSmokeOffset and per-facing emitter
attachment are not implemented. These policies must not be treated as observed
particle physics. Health recovery and death stop new emission; emitted puffs
finish their own clips. Loading restores their original positions and ages.
Later emissions still use current health, position and absolute tick (#1219).

Smoke shares the existing 128-entry clip and 64-frame FIFO caches, with a separate
global 128-puff cap and each emitter's declared ParticleCap (1-64). System lists
stop at 32 names; spawn/state intervals allow 1-240 source ticks. Canvases are
capped at 512x512 with at most 256 actual SHP frames, and every selected range
must fit the parsed sheet before decoding. Invalid optional art never hides a
parent unit. No particle count, clock, RNG call or field is added to sim/saves.

Authored checks cover exact health boundaries, malformed definitions, hostile
canvases, frame/alpha bytes and independent animation/particle cache clocks.
Retail checks compare all 20 particle canvases against independently decoded
SHP indices and ANIM.PAL. Native tests apply a controlled actual shot, compare
visible/hidden smoke composition, verify fixed emitted positions, recovery,
death, global/per-emitter caps and same-tick emission suppression. Repeated
redraws preserve encoded Sessions; two fresh-cache restores produce identical
future frames and saved bytes. `OPENYR_DAMAGE_SMOKE_PROOF` with
`cargo test -p yr-app retail_damage_smoke -- --nocapture` exports focused
native frames and a controlled damaged EB1 save outside git. Original cadence,
physics, palettes/lighting and physical Mac display calibration remain open.

## Force Shield invoke animation and building tint (#687)

Installed `RULESMD.INI` sets `[General] ForceShieldInvokeAnim=FORCSHLD` and
`[AudioVisual] ForceShieldColor=6`, where entry 6 of `[ColorAdd]` is
`HighBlue=0,0,24` in RGB565 channels. `ARTMD.INI` defines `[FORCSHLD]` with
`Rate=450`, `Translucent=yes` and `Translucency=25`. `FORCSHLD.SHP` in
`RA2MD.MIX/CONQMD.MIX` is 83,664 bytes with 22 frames on a 140x136 canvas,
decoded with `ANIM.PAL` at straight alpha 191 (`255 * 75 / 100`). At
`Rate=450` (two ticks per frame) the clip plays once across ages 0 through 43
and expires at age 44.

The [Ares Force Shield page](https://ares-developers.github.io/Ares-docs/new/superweapons/types/protect.html)
gives the animation a height of 5 and no unit. The installed rules measure
`PrismSupportHeight` and the missile altitudes in leptons, and in leptons a
height of 5 is about one pixel. That is a guess, so OpenYR draws the clip once
at the centre of the target cell with no offset. It inherits the targeted building's foundation, so world painter order
draws it above the targeted building while foreground neighbours still occlude
it. The clip is transient presentation state, never
saved, and spawns only when the target cell is in local sight.

While the simulation covers a building (`building_shield_ticks > 0`), OpenYR
expands the validated `[ColorAdd]` RGB565 entry (`HighBlue` becomes additive
RGB `[0, 0, 197]`) and adds it with saturation to every opaque body pixel of
the building's sprite layers. Ground bibs, shadows, units and the plain
markers drawn for missing artwork stay untinted. Because the tint reads live simulation cover
directly, it stays accurate on the first and last covered ticks, immediately
after loading a save, after an engineer capture and when a covered building
packs into a vehicle. Unseen enemy buildings and neutral exteriors outside
current sight are not tinted. Missing artwork, missing `[ColorAdd]` entries or
out-of-range indices leave the match playable and draw nothing extra.

The exact vertical unit of height 5, the blending curve of the invoke dome,
RGB565 versus 8-bit additive rounding and whether ground bibs or lighting
interact with the tint in the original game have not been compared against
original-game captures.

## Weapon beams (#1805)

`yr-render::BeamStyle` resolves three instant-hit beam classes from merged
rules and `PALETTE.PAL`, following ModEnc documentation for `IsLaser`,
`LaserDuration`, `LaserOuterSpread`, `IsHouseColor`, `IsElectricBolt` and
`IsRadBeam`.

- `IsLaser=yes` draws a core and outer halo for `LaserDuration` frames (10 when
  omitted, 15 in every installed laser weapon). `IsHouseColor=yes` uses the
  owner's remap colour; otherwise `LaserInnerColor`, `LaserOuterColor` and
  `LaserOuterSpread` supply the colours.
- `IsElectricBolt=yes` draws three woven lightning strands using entries 10 and
  15 of `PALETTE.PAL` (`[81, 81, 255]` and `[255, 255, 255]` in the retail
  install), or entries 5 and 15 (`[255, 255, 85]` and `[255, 255, 255]`) when
  `IsAlternateColor=yes`.
- `IsRadBeam=yes` draws a sine wave for 15 frames with an amplitude of 40
  leptons. The colour comes from `[Radiation] RadColor` (`[0, 255, 0]`), or
  from `[AudioVisual] ChronoBeamColor` (`[128, 200, 255]`) when the weapon's
  warhead sets `Temporal=yes`.

Missing, unparseable or out-of-range values (including durations outside
`1..=600`, invalid RGB triples, missing warheads or a missing `PALETTE.PAL` for
electric bolts) resolve to `None` and draw nothing. `IsMagBeam` (Magnetron)
and `IsSonic` (Dolphin) stay separate. Prism Tanks, Prism
Towers and Tesla Coils draw one beam for each shot.

`EffectScene` records active beams from `Event::Fired`, `Event::GarrisonFired`
and instant `Event::Impact` events, preserving the impact point and pre-step
poses when a shooter or target dies on the firing tick. At most 256 beams stay
alive at once, evicting the oldest when full. A loaded match starts with no
beams.

Split shots (#1804) draw from `Event::SplitImpact`. Each beam runs from the
parent impact to the split target, or to the random cell a left over shot
landed on, in the split weapon's own style. The same sight check applies, so
a split in hidden ground draws nothing. One elite Prism Tank volley makes 21
beams, so ten of them pass the 256 cap and the oldest beams go first. Split
weapons play their own `Report` at the split target. `TeslaFragment` reports
`TeslaCoilAttack` and the comet fragments report nothing. A split target
also explodes with the split weapon's warhead art at the target, the way an
ordinary impact does, so an elite Tesla split shows `TSTIMPCT` there and
never at the parent impact. None of this has been compared with the
original game. Randomness for electric bolt vertices and `LaserOuterSpread` comes from
a pure hash of the draw tick and shooter ID, never the simulation RNG, so
redraws on the same tick match and drawing never alters state hashes or saves.

Sight is checked per cell along the straight line from shooter to target, at
creation and for every drawn pixel, so hidden shooters do not reveal their
position and partly hidden beams show only their visible cells. The curve of a
bolt or wave can reach a few pixels past the edge of a visible cell. A beam
joins `yr_render::depth::painter_order` once, at its midpoint (promoted to a
shooter or target building foundation when the midpoint falls inside that
building). A building in front of the midpoint covers the whole beam, and one
that a long beam crosses elsewhere can be drawn on the wrong side of it.

Both ends stay where they were on the firing tick, so a beam does not follow a
unit that drives on. A beam at an aircraft ends at the ground beneath it.
`Lunarlaser` is the only installed beam weapon that may hit aircraft.

These presentation choices have not been compared with the original game yet:
laser line thickness, outer glow width, the outer glow at half the house
colour and linear fade cadence; electric bolt duration (15 frames) without a
fade, three-strand geometry and per-frame change rate;
radiation wave cycle count, endpoint taper and phase step; and the exact
drawing order of beams relative to overlapping sprites.

Run `cargo test -p yr-render --lib -- beams::` for the rule and retail
buildable beam table checks, and `cargo test -p yr-app --bin openyr --
beam_tests::` for authored end-to-end tests. Setting
`OPENYR_WORLD_FEEDBACK_PROOF` writes authored mid-life proof PNGs for house
and fixed lasers, normal and alternate bolts, and radiation and temporal waves.

## Lines and marks of mind control (#964)

A new link draws a line from the controller to its victim for
`MindControlAttackLineFrames=` frames, which everybody sees. After that it
shows while either end is selected. The line starts at `PrimaryFireFLH` and
has the colour of the side that controls. The notes of patch 1.001 and the
comments in `rulesmd.ini` describe those times. That the line is a thin arc is
an OpenYR choice, as are its height and width.

`ControlledAnimationType=` plays over the victim until the link ends. The
installed clip sets `LoopCount=-1`, which means that it never ends by itself.
Ordinary effects still refuse that value, because nothing would remove them.

`YuriMindControlSound` plays when a mind is taken, `MindClearedSound` when it
is free again and `MasterMindOverloadDeathSound` when a controller starts to
hold too many. Each needs the unit to be in sight. A psychic wave plays
`Report=` and `Anim=` of its weapon like any other shot.

Nothing here has been compared with the original game.
