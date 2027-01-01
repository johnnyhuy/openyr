# Audio: AUD, AUDIO.BAG/IDX, IMA WAV

All retail audio is IMA ADPCM, 22,050 Hz, decoded to signed 16-bit PCM by
`crates/yr-formats/src/audio.rs`. `mix-dump wav <archive>:<path> out.wav`
exports any of the three containers. Bank entries are addressed as
`<archive>:<path>/AUDIO.BAG#<name>`.

Canonical 16-bit WAV export is fallible (#390). `encode_wav` requires complete
mono/stereo frames and a nonzero rate. It checks block alignment, byte rate,
sample byte count, RIFF size and platform allocation limits before reserving
the output buffer. A valid 8-bit source at rate 4,294,967,295 cannot be exported
as 16-bit PCM because doubling its byte rate exceeds the RIFF field. The CLI
reports the error before creating or replacing the destination; supported
exports retain their exact bytes. The native recorder propagates encoder
errors before opening its output and retains its existing streaming size cap.
Simulation and save formats are unchanged.

## Containers

| Container | Where | Used for |
|---|---|---|
| `.AUD` (Westwood) | `ra2.mix/LOCAL.MIX`, `SIDENC0x.MIX` | score/menu loops, `INTRO.AUD`, side speeches |
| `AUDIO.BAG` + `AUDIO.IDX` | `language.mix/AUDIO.MIX`, `langmd.mix/AUDIOMD.MIX` | unit voices and sound effects (`ichratta`, ...) |
| RIFF WAV, format `0x11` | same `AUDIO.MIX` archives | EVA lines (`CEVA060.WAV`), 1,223 files |

The `AUDIO.MIX` archives have **classic (flagless) headers but CRC32 entry
IDs**. `MixArchive::get` therefore tries the CRC hash first for every archive.

### AUD

```
u16 sample_rate      22050
u32 size             file size - 12
u32 output_size      decoded bytes
u8  flags            1 stereo, 2 16-bit (retail: always 2)
u8  codec            99 = IMA ADPCM (retail: always 99)
chunks:
  u16 in_size, u16 out_size, u32 0x0000DEAF, in_size bytes of nibbles
```

Nibbles are low-first, and the IMA predictor/index state **carries across
chunks** (no per-chunk header). A chunk yields `out_size / 2` samples. Full
chunks are 512 bytes in, 2,048 bytes out. **Retail final chunks may claim
one more sample than their nibbles hold** (`out = in*4 + 2`, 7 of 23 files,
e.g. `INTRO.AUD`, `EFFICIEN.AUD`). Decoding stops when the nibbles run out.

The menu match worker checks Cancel before decoding AUD and after each
chunk (#917). Cancellation drops the partial PCM and ends theme
selection. An authored retry verifies predictor continuity and the
opening track order after skipping malformed data.

### AUDIO.IDX / AUDIO.BAG

```
IDX: char[4] "GABA", u32 version = 2, u32 count,
     count x { char[16] name, u32 offset, u32 size, u32 sample_rate,
               u32 flags, u32 chunk_size }
BAG: raw sample data at [offset, offset + size)
```

Flags: `1` stereo, `2` PCM, `4` 16-bit, `8` IMA ADPCM. Retail combinations:

| Flags | Meaning | Entries (both banks) |
|---|---|---|
| 12 | 16-bit mono IMA, 512-byte blocks | 3,318 |
| 13 | 16-bit stereo IMA, 1,024-byte blocks | 7 |
| 6 | 16-bit mono PCM | 105 |
| 7 | 16-bit stereo PCM | 8 |

IMA entries are Microsoft IMA blocks with `chunk_size` as the block size
(below). Entries tile the bag exactly (`language.mix` bank: 1,153 entries,
17,643,176 bytes).

Match setup checks Cancel between batches of 64 index entries (#925).
The decoder checks the declared table length against its input before
allocating. Cancel discards the unfinished bank. Retries preserve source
precedence, the first duplicate sample and exact PCM.

### Microsoft IMA (WAV `0x11`, bag IMA entries)

Each block restarts the decoder from a per-channel header
`i16 predictor, u8 index, u8 0`. The predictor is the first output sample.
The header is followed by 4-byte groups alternating between channels, each
holding 8 low-first nibbles. Mono 512-byte blocks hold 1,017 samples. The
WAV `fact` chunk gives the true frame count, and the final block is padded.

Match loading checks Cancel between IMA blocks and after each 64 KiB of
PCM input in WAV and bank entries (#919). Cancel drops partial samples
and exits theme selection. Authored PCM and IMA fixtures preserve
decoded samples and track order on retry.

### WAV container validation

The decoder bounds chunk reads by the declared RIFF size (#387). It rejects
an incomplete chunk header, a chunk payload beyond that boundary, or missing
odd-length chunk padding. Bytes after the RIFF container are ignored and
cannot supply a missing format or data chunk. Unknown complete chunks and
data-before-format ordering remain supported.
The match worker also checks Cancel between RIFF chunks (#919).

Supported WAV output is mono or stereo with a nonzero sample rate. PCM 8-bit
and 16-bit headers must declare exactly `channels * bytes_per_sample` block
alignment, the corresponding checked byte rate, and complete frames. IMA
block decoding and `fact` trimming retain their existing policies. This does
not add new codecs or change ADPCM predictor math.

Authored parser controls cover both channel counts and PCM depths, padded
odd chunks, container boundaries and IMA fact trimming. CLI checks retain an
existing export on malformed input and report each invalid WAV while scanning
valid neighbors. Native sound lookup falls back from a malformed loose WAV to
its paired bank entry, caches that result and keeps unrelated samples usable.
The retail census still decodes all 1,223 WAVs without parser errors.

## Two IMA roundings

The two packings use different nibble expansions, and each matches ffmpeg
bit-exactly only with its own:

- **AUD** uses the multiplicative form `diff = ((2*d + 1) * step) >> 3`
  (ffmpeg `adpcm_ima_ws`).
- **MS IMA** (WAV, bag) uses the reference bitwise form
  `step>>3 + (d&4 ? step) + (d&2 ? step>>1) + (d&1 ? step>>2)`
  (ffmpeg `adpcm_ima_wav`, 4-bit path).

## Verification (retail corpus)

- `mix-dump scan` decodes every file: 23 AUD, 1,223 WAV (1,197 mono,
  26 stereo), 3,438 bank entries, zero errors.
- Bit-exact against ffmpeg 7: all 23 AUD files (`-f wsaud`), 60 WAVs, and 27
  bank entries (both stereo IMA entries plus 25 mono), the latter by wrapping
  each entry in a `0x11` WAV header. ffmpeg emits the padded tail of the
  final WAV block; we truncate to the `fact` count.

## Runtime lookup and playback (retail EB1, 2026-10-23)

`yr-app::audio` keeps audio outside the deterministic simulation. The window
opens the default output through [CPAL](https://docs.rs/cpal/0.18.2/cpal/),
which uses CoreAudio on macOS. Missing files leave the match running silently.
An unavailable device is retried by an audio worker. M toggles mute without
pausing playback.

Observed in the retail INIs and archives:

- `rulesmd.ini` assigns `VoiceSelect`, `VoiceMove` and `VoiceAttack` to
  sound definitions. `E1` uses `GISelect`, `GIMove` and `GIAttackCommand`.
  Its `Primary=M60` resolves to `Report=GIAttack` when a `Fired` event arrives.
  Weapon reports and death sounds follow local sight (#724, #946). Owned
  entities and matches without tracking retain their sounds. Other entities
  remain audible on explored ground when fog is off and need current sight
  when fog is on. An entity removed on the firing tick uses its last sight
  check.
  `DieSound` is resolved from the last known type after a `Died` event.
  Buildings without that key inherit `[AudioVisual] BuildingDieSound`.
  In retail data the construction yard inherits `BuildingGenericDie`
  (six samples, `bgendiea` through `bgendief`), while the Allied power
  plant supplies its own `PowerPlantDie`. An explicit empty key is silent.
  Map INI entries override these rules. Direct launch and recording check the
  install for the map name first, then read the supplied file path (#508).
  Menu loading prepares the bank and opening tracks on its worker using the
  map INI already parsed for the match (#849).
  Audio preparation checks Cancel between INI line batches in
  `SOUNDMD.INI`, `EVAMD.INI` and `THEMEMD.INI`, and while building the
  typed sound registry (#921). Unlisted sections use the registry's
  case-insensitive index. Retries preserve registration order, duplicate
  diagnostics and cue defaults.
- For harvest orders, `CMIN` sets `VoiceHarvest=ChronoMinerHarvest` and
  `HARV` sets `VoiceHarvest=WarMinerHarvest`. OpenYR uses `VoiceMove`
  for ordinary movement and as a fallback when a miner omits `VoiceHarvest`.
- `soundmd.ini` has whitespace-separated sample stems in `Sounds`, sometimes
  prefixed with `$` for voices. `GISelect` lists `$igisea` through `$igisef`.
  `Volume=85` becomes 0.85 gain. With `Control=random`, OpenYR draws a fresh sample for
  each playback. Consecutive draws can repeat. If a candidate cannot decode,
  the bank draws from the remaining entries until one plays or the list runs
  out. Events without random control cycle in list order, resuming after
  the last playable entry. Sample selection has its own seeded generator,
  independent of pitch and simulation. [Match saves](save.md#sound-choices-1206)
  retain both audio generators and the ordered cursors. The original game's repeat policy
  and random sequence remain unmeasured (#610).
- `soundmd.ini` documents `Volume=` as a percentage in the range 0..100 and
  opens with a `[Defaults]` section whose `Volume=80` applies to every event
  that does not declare its own. The typed `yr_rules::SoundData` owns that
  policy; the application resolves an event's volume from the event first and
  the default second. 166 of the 819 registered retail sound events declare
  no volume, including `GrizzlyTankAttack`, `PlaceBuilding` and
  `PowerPlantDie`.
- Eight retail unit types set `CreateSound` in `RULESMD.INI`, including
  the SEAL (`GHOST`) and Kirov (`ZEP`). All eight events declare
  `Type=Global` in `SOUNDMD.INI`. For example, `SealCreated` plays
  `iseasea` and `KirovCreated` plays `vkirsea`. OpenYR submits the
  configured effect when either factory owner rolls out the unit. Only
  the player's own factory also triggers unit-ready EVA (#675).
  When a unit omits `CreateSound`, infantry inherit `CreateInfantrySound`,
  vehicles inherit `CreateUnitSound` and aircraft inherit `CreateAircraftSound`
  from `[AudioVisual]`. All three are empty in the stock install. Maps can supply them. An explicitly empty per-unit key keeps
  that rollout silent (#681).
- `evamd.ini` maps event names directly to side-specific samples. The local
  player country selects `Allied`, `Russian` (the retail key for Soviet
  speech) or `Yuri`, including after disk save reconstruction (#398). Allied
  `EVA_UnitReady` maps to `ceva062`, training to `ceva066`, victory to
  `ceva022`, defeat to `ceva023`. Soviet training uses `csof066`. Yuri unit
  ready uses `cyur062` and Yuri training uses the `Yuri=` sample on the same
  event. CSF sound
  references remain a fallback when an EVA event is supplied as a `VOX:*`
  label. A missing or undecodable selected-side sample stays silent; another
  faction's voice is not substituted. The front menu retains the Allied bank
  default and its independent intro theme.
- Both sound banks must stay paired with their own index. In this install,
  `AUDIO.IDX` resolves to `LANGMD.MIX/AUDIOMD.MIX` (2,285 entries), while
  `LANGUAGE.MIX/AUDIO.MIX` has 1,153 more. The VFS winner is searched first,
  then the YR and RA2 archive banks. Loose WAV/AUD samples take precedence.
  OpenYR accepts the first candidate with at least one complete frame,
  mono or stereo channels, a whole number of frames and a sample rate from
  1 to 192,000 Hz. If a candidate decodes outside those playback limits,
  lookup continues. The cache stores the first playable copy or a miss
  after all candidates fail (#482).
- `thememd.ini` lists `BrainFreeze` as the first normal theme, with
  `Sound=BrainFre`. Its stereo IMA WAV is in `THEMEMD.MIX`. The match starts
  with the first playable normal theme. Match Controls resolves the theme's `Name` label
  in `RA2MD.CSF`. The English table gives `Brain Freeze` for
  `THEME:BrainFreeze`. A missing or blank translation falls back to the
  theme ID (#720). The player can select the next playable normal theme in
  list order (#697).
  The same order applies when a track ends, including while the game is paused.
  Selection wraps, skips undecodable samples and excludes Intro, Loading and
  entries marked `Normal=no`. A single playable track keeps looping. An empty
  list leaves the soundtrack controls hidden. Menu music keeps its separate
  looping intro path.

The mixer converts mono/stereo PCM to the output rate using linear
interpolation. Music runs at 18 percent, voices/EVA at 80 percent and
weapon/death effects at 50 percent, multiplied by the definition's volume.
A new order replaces the previous order response. Selection can
overlap an order. EVA lines play serially with at most
eight waiting. When a line finishes, the mixer reserves its voice for the
oldest waiting announcement before accepting new submissions. That line
starts on the next output frame, even if a new cue arrives between device
callbacks or offline render ticks (#472). At most 32 voices and 64 device
commands are retained.
Repeated EVA notifications have cooldowns to avoid a line for every casualty.
The callback receives decoded PCM only; archive reads and decoding stay on
the app thread. The match keeps one upcoming playable track ready. The device
callback reports the completed selection to the app, which submits the next
track and updates Controls on redraw. A manual skip supersedes completion of
the previous selection. The WAV recorder uses the same mixer and starts the
next track at the frame boundary, including inside one capture tick. Spatial
attenuation remains open.

`openyr <gamedir> EB1.MMX --frames <dir> 300 900 1500 1800` now writes
`audio.wav` (44,100 Hz stereo PCM) and `audio-cues.tsv` beside the frames.
The cue log records simulation ticks at which sounds are submitted; EVA
playback can start later because speech is serialized. The WAV uses the
same mixer as the device callback and lasts one fifteenth of a second per
tick at Normal speed. Slow, Fast and Very Fast use 4,410, 1,470 and 735 stereo
frames per tick (#877, #951). Each preset produces 44,100 frames over one second of
its simulation ticks. The WAV is an offline mix.
These outputs contain retail audio/art and must remain outside git.

Frame exports also write `frame-timing.json` (#879). It records
`ticks_per_second`, `audio_sample_rate`, the loaded `start_tick`, the last
simulated `end_tick`, and the WAV's total `audio_frame_count`. Each entry in
`frames` contains an absolute tick and a zero-based, half-open stereo frame
span from `audio_start_frame` to `audio_end_frame`. The span covers the audio
rendered while advancing to that tick. A still at the loaded tick has span
`[0, 0)`. Duplicate requests yield one entry, in increasing tick order, and
every sidebar image for a tick uses its same span.

Use `audio_end_frame / audio_sample_rate` for an image's playback timestamp
and divide each adjacent offset difference by the same rate for its duration.
This preserves gaps in sparse captures. Compare `audio_frame_count` with the
WAV's sample frames per channel to check the full span, including time after the
last still if `--ticks` requested more simulation.

## Player-side EVA checks (#398)

Before the fix, actual Soviet infantry production submitted `ceva066` at tick
1 while the retail `Russian` key specified `csof066`. The Allied control and
its disk-restored match retained `ceva066` and the `ceva062` unit-ready cue.
The new check exercises actual infantry production in both player sides with
an opposite-side opponent, repeats after disk save/load, compares every
submitted EVA sample against the selected retail key, and checks complete
encoded Session bytes around audio construction, commands and updates.

Authored checks use distinct PCM samples for all nine supported countries,
retain effect gain and CSF-label fallback, and exercise missing-side and
missing-sample recovery without retail data. Set `OPENYR_EVA_PROOF` to an
external directory and run `cargo test -p yr-app --lib retail_eva_uses_the
-- --nocapture` to retain six 12-second mixer WAVs, cue logs and the three input
saves. Allied, Russian and Yuri are separate tests, so they can run side by side,
and each exclusively claims a new child directory. These are offline
shared-mixer captures, not physical CoreAudio output or original-game timing
observations. Retail audio must stay outside Git.

## Stop orders (#592)

Retail `RULESMD.INI` sets `[AudioVisual] StopSound=CommandBar`.
`SOUNDMD.INI` assigns it the sample `ucommand`. Pressing S plays the
configured effect once for the selected group. A map can replace the
sound or silence it with an empty value.

## Credit counter (#576)

The retail `[AudioVisual] CreditTicks` pair lists the rising sound first and
the falling sound second. `SOUNDMD.INI` assigns `CreditUp` the sample
`ucredup` at 20 percent volume and `CreditDown` the sample `ucreddn`
at 30 percent. Both have a one-voice limit.

OpenYR initialises the audio scene with the displayed credit count from
the fresh or restored match. Each tick that changes the digits submits
one effect in the direction of the change, including while a refund counts
up (#1013). Loading itself, unchanged digits and empty entries stay silent.
The original counter's playback cadence remains unmeasured.

## Production payment warnings (#522)

EVA announces `EVA_InsufficientFunds` when a player factory first fails
to pay a production instalment, even if a few credits remain. Multiple
failed payments on the same tick share one warning. A continuing stall
stays quiet. A later stall can trigger the warning again after its existing
60-tick cooldown. Held orders, missing factories, completed structures
and the computer's spending do not trigger the player's warning.

## Base attack warnings (#539)

When a weapon damages a local structure, the match plays the sound named by
`[AudioVisual] BaseUnderAttackSound` and queues `EVA_OurBaseIsUnderAttack`.
The retail siren is `BaseUnderAttackSiren`, sample `ubase`, at critical
priority and 55 percent volume. Allied EVA uses `ceva054` and Soviet EVA
uses `csof054`.

The hit records the structure owner before removal, so a lethal first hit
also triggers the warning. Unit hits, hits on other owners' structures and
zero-damage impacts stay quiet. Further hits on any local structure stay quiet until 60 ticks (four seconds)
have passed since the previous hit. Original warning timing remains unmeasured.

## Ore miner attack warnings (#668)

Retail `EVAMD.INI` assigns `EVA_OreMinerUnderAttack` to `ceva037` for
Allied players and `csof037` for Soviet players. A hit that damages a
player harvester queues the line, even when the hit destroys the miner.
OpenYR shares one warning across the player's miners and rearms it after
60 ticks without damage to any of them. Base attacks use a separate timer.
The original game's repeat interval remains unmeasured.

## Unit loss announcements (#598)

Retail `EVAMD.INI` gives `EVA_UnitLost` the text "Unit lost." and the
samples `ceva064` (Allied) and `csof064` (Soviet). OpenYR queues this line
when a local unit dies. Losing a structure plays its death effect and leaves
the speech cooldown available for the next unit casualty. Local unit losses
within 60 ticks still share one announcement.

## Rejected building placement (#623)

Retail `EVAMD.INI` assigns `EVA_CannotDeployHere` to `ceva063` for the
Allied voice and `csof063` for the Soviet voice. OpenYR submits the line
when a map click shows "Cannot place here". Hovering over a blocked site,
cancelling placement and placing successfully leave the warning silent.
The Deploy key also submits the line when a selected deployable vehicle has
a blocked footprint and no deployment or packing order can be issued (#832).
The same cooldown covers both actions. A plain keypress with no deployable
selection, a held repeat or a muted match leaves the warning silent.
Repeated rejections share a 15-tick speech cooldown in OpenYR. Original
repeat timing remains unmeasured.

## Garrison entry and evacuation (#1145, #1146)

An offline match used a neutral office with two places. Selecting a
person and giving the order each started a response. Two more sounds
started together when the first person reached the office. A second
arrival filled the other place silently. Pressing D to empty the office
started one voice. Sending both people back produced one pair again.
Two people entering an empty neutral bunker also produced one pair.

I repeated the office trial with three sound substitutions in a private
copy. The table gives the time between the first DirectSound play and
stop calls for each buffer, rounded to hundredths of a second. The
voice channel was muted. These times identify which setting the game
used. They include buffering and do not set playback durations.

| Setting | Installed | With replacement |
| --- | ---: | ---: |
| `BuildingGarrisoned` sample | 2.32 s | 0.26 s |
| `EVA_StructureGarrisoned` Allied line | 1.28 s | 0.52 s |
| `EVA_StructureAbandoned` Allied line | 1.31 s | 4.12 s |

The installed `[AudioVisual] BuildingGarrisonedSound` selects
`BuildingGarrisoned`. Its `SOUNDMD.INI` entry names `ugarris` at 55 percent
volume. The mono sample has 47,888 frames at 22,050 Hz. The two lines
in `EVAMD.INI` use suffixes 107 and 108 with `ceva`, `csof` or `cyur`.

OpenYR remembers the first occupant's side separately from ownership.
When a local unit opens an empty site, OpenYR queues speech and plays
the effect if the site is visible. Loading a match seeds occupancy
without playing anything. A surviving building emptied by damage uses
the same announcement as an ordered exit. The Soviet office trial
below confirmed that pair. Destruction has its own effects.

### Rival entry and firing windows (#1245, #1246)

In an offline skirmish both offices were in view. A map override set
`BuildingGarrisonedSound=IFVTransform` and silenced the rifles. The
computer took the office on the right without starting the effect or
the announcement. The first local arrival on the left started both
together. The effect played to the left for 1.04 s and the muted voice
buffer ran in the centre for 1.28 s. In a separate neutral bunker test,
two local soldiers joined three rivals one at a time. Each order got
a reply. Neither arrival repeated the opening sound.

With rifle reports enabled, two computer occupants fired from alternating
positions on the right. A single local occupant fired from the left.
To isolate the individual shots, a further trial used one `CATEXS07`
office at about x = 736 on a 1344 pixel field. The `UCPara` overrides
set `Report=IFVTransform`, `Damage=1` and `ROF=60`. The table excludes
the initial entry effect. Pan is in hundredths of a decibel.

| Soldiers | Shots | Repeating pan values |
| ---: | ---: | --- |
| 1 | 10 | +120 |
| 2 | 26 | +120, +14 |
| 3 | 29 | +120, +14, +74 |

The first three `MuzzleFlash` offsets in the art are (45, 26), (-45, 35)
and (8, -3) in native pixels. OpenYR uses the firing slot and projects
its offset from the same foundation cell as the flash. Missing offsets
use the building centre. The camera fit below approximates the measured
balance. These trials did not measure distant shots or off-screen limits.

## Unit gunfire (#1787)

Unit gunfire has not been recorded in the original, so this follows the
measured behaviour of occupied-building shots and movement sounds.
Ordinary unit weapon reports now take the same camera balance as
building shots, for the primary and secondary slots and for burst
follow-up shots. The balance comes from the unit's position on the
firing tick and the current camera. A shooter removed on that tick keeps
its last position, so the report still comes from the place it fired
from. Shooters at or past the screen edge keep
the clamped edge balance, and playback without a camera stays centred.
Whether a report plays at all still follows local sight, so a shooter
hidden by fog stays silent. Unit replies, EVA announcements and
interface sounds stay centred. Distance volume through `Range` and
`MinVolume` remains separate unmeasured work.

## Unit replies and physical entry sounds (#1238, #1239, #1240)

With sound at 0.03 and voice at zero, an offline office entry started
two centred buffers at -5644 hundredths of a decibel. Selecting the unit
started the first. Giving the order started the second 0.60 seconds
later, while the first still had about 0.45 seconds to play. The first
arrival started the building effect at -6644 and the announcement at
-10000. A two-person boarding order started 0.67 seconds into a
0.79-second selection reply. OpenYR sends both unit replies to Sound
and announcements to Voice. The mixer's overall gain curve is still
an approximation.

Dragging a box around two people gave one reply. Starting with one
selected conscript and pressing T to select five gave four more.
Expanding one to eight started five, matching the default event limit.
Repeating T without adding anyone was quiet. One group order produced
one reply. OpenYR reads VoiceSelect on selection. The destination
determines which [order reply](#entry-orders-and-carrier-movement-1256-1257-1258)
plays before arrival.

| Action | Sound setting or event | Sample |
| --- | --- | --- |
| First occupant, local and visible | BuildingGarrisonedSound | ugarris |
| Local garrison and evacuation | EVA_StructureGarrisoned and EVA_StructureAbandoned | ceva, csof or cyur with 107 and 108 |
| IFV entry and exit | IFVTransform | vifvtran |
| Other configured carriers | EnterTransport and ExitTransport | genter1a and gexit1a |
| Tank bunker walls up and down | TankBunkerUp and TankBunkerDown | btanupa and btandowa |
| Bio reactor in either direction | BioReactorEnter | bbioenta |
| Grinder entry | GrinderGrinding | bgrinda |

FV sets both transport keys to IFVTransform. BFRT, HTK, LCRF, SAPC,
YHVR, SHAD, SCHP and SCHD use the other pair. The flak track trial
gave five entry sounds and four audible exit sounds for five people.
ExitTransport limits simultaneous copies to two. There is no grinder
exit setting with a sound. The final three rows and the other carrier
types are data observations, not independent gameplay trials.

The retail entry inventory test follows 65 infantry definitions and
nine carrier mappings. Including carrier movement, engineer orders,
repair, capture and building damage, it decodes 427 distinct samples
from 108 named sound events and 33 faction lines. The silent Dummy
definition has no sample. A sound mapping does not establish which
units can enter a particular site.

The field extended from x = 0 to 1344 in a 1512 pixel window. The
following positions are approximate host centres. Pan is the signed
DirectSound attenuation in hundredths of a decibel.

| Host | x | Pan |
| --- | ---: | ---: |
| Office | 440 | -269 |
| Office | 860 | 201 |
| Bunker | 920 | 304 |
| Flak track | 582 | -105 |
| Flak track | 798 | 136 |
| IFV | 808 | 152 |

The far speaker's amplitude relative to the near one is
`10^(-abs(pan)/2000)`. A linear fit to the reduction gives 0.78 times
the distance from centre in half-field widths. OpenYR samples the host
position at the start of the effect. It caps the offset at the field
edge and centres playback without a camera. Edge positions and other
window sizes remain unmeasured.

## Entry orders and carrier movement (#1256, #1257, #1258)

In private offline skirmishes I assigned different existing sounds to
the same conscript's order settings. The table gives the duration of
the centred reply in seconds. The host played a separate effect on
arrival. A bunker also gave the 0.52 second reply in the first trial.

| VoiceCapture | VoiceEnter | VoiceMove | Office | Flak Track |
| --- | --- | --- | ---: | ---: |
| ExitTransport | BuildingGarrisoned | IFVTransform | 0.53 | 2.29 |
| BuildingRepaired | IFVTransform | BuildingGarrisoned | 1.81 | 1.03 |
| absent | IFVTransform | BuildingGarrisoned | 1.04 | 1.03 |
| BuildingRepaired | absent | IFVTransform | 1.81 | 1.04 |

Building orders try VoiceCapture, VoiceEnter and VoiceMove in that
order. Boarding skips VoiceCapture. E1, E2 and INIT only set VoiceMove
among these three, so they still use GIMove, ConscriptMove and
InitiateMove. The distinction matters for map overrides.

A Flak Track turned to unload without changing cells. With
MoveSound set to BuildingRepaired, the 1.80 second marker and the
0.52 second exit effect started together at pan +286. A second trial
at +269 gave the same pair. After another passenger boarded, unloading
without a turn gave only the exit effect. OpenYR starts the engine
once per visible turn. Loading during the turn skips that start.

A single movement clip gave 31 pan values from -44 to +515. On two
further trips the replacement marker moved from +286 to +168 and
from -415 to -269 while the order replies stayed centred. OpenYR
updates the field balance of playing movement sounds each visible
tick, including during the delay. The tests also cover looping clips.
Only the Flak Track was measured for movement and unloading here.

## Engineer and wrench sounds (#567, #1249, #1250, #1252)

In a private offline skirmish I assigned distinct sound events to the
Allied engineer's five order settings. With `VoiceCapture=IFVTransform`,
capture and repair orders on a damaged power plant started centred
buffers lasting 1.02 s and 1.04 s. Swapping the capture and entry markers
made the repair reply at a civilian office last 2.30 s, matching the new
capture marker. The separate arrival effect still lasted 1.01 s. Times
are between DirectSound play and stop calls, rounded to hundredths.

| Action | Setting | Installed event or sample |
| --- | --- | --- |
| Allied engineer order | VoiceCapture | EngAllAttackCommand |
| Soviet engineer order | VoiceCapture | EngSovAttackCommand |
| Yuri engineer order | VoiceCapture | EngYuriCapture |
| Engineer restores health | BuildingRepairedSound | BuildingRepaired, urepair at 55 percent |
| Start or cancel a paid repair | GenericClick | MenuClick, umenucl1 at 60 percent |
| Start a paid repair | EVA_Repairing | ceva057, csof057 or cyur057 |

The two installed arrival effects at a power plant and office on the
right lasted 1.80 s and 1.79 s with pan +234 and +358. The replacement
at an office on the left had pan -234. The engineer disappeared when
health returned to full. No additional speech started on arrival. OpenYR
uses the building position at that tick and keeps the order reply centred.
The Soviet and Yuri replies come from the installed rules and native
playback tests. Only the Allied engineer was measured in the original.

I also started, cancelled and restarted paid repairs on the left and
started one on the right. With credit ticks muted, all four clicks
lasted 0.27 s with pan -201 or +201. The three starts each queued one
centred announcement. Replacing `GenericClick` with `IFVTransform` changed
the click to 1.02 s. Neither job produced another sound at full health.
This corrects the assumption in #567 that a paid repair played the
engineer effect on its last step. The trials gave no evidence for
`EVA_StructureRepaired` on either path.

## Production queue controls (#530)

The retail `EVAMD.INI` assigns `EVA_OnHold` to `ceva056` (Allied) and
`csof056` (Soviet). For `EVA_Canceled` it assigns `ceva051` and `csof051`.
OpenYR submits the hold line when an unfinished order enters hold and the
cancel line when the queue removes an order, even if it has spent no credits.
Resuming work, repeating a hold and cancelling an absent order stay quiet.
Two accepted edits on one tick submit their lines in command order to the
existing EVA speech queue.

## Default sound volume

The retail `soundmd.ini` header documents `Volume=` as a percentage in the
range 0..100 and states that its `[Defaults]` section holds the defaults for
all events. That section sets `Volume=80`. The application previously read
only an event's own `Volume=` key, so the 166 of 819 registered retail sound
events that declare none played at full volume instead of 80 percent. The
affected events that a normal match reaches are `GrizzlyTankAttack` (the
105mm report), `PlaceBuilding` and `PowerPlantDie`.

`yr_rules::SoundData::volume` resolves the value: the event's own volume
first, the `[Defaults]` volume second. `yr-app::audio::SoundBank` multiplies
that percentage into the cue gain, so the offline mix and the device stream
change together. Events that declare a volume keep it, and an event with no
volume and no default keeps full gain.

Spatial attenuation (`Range` and `MinVolume`) and delivery type (`Type`)
remain fidelity work.

The retail checks read `OPENYR_GAMEDIR` when it is set and report a missing
explicit path instead of skipping. They assert the resolved retail gains for
`GrizzlyTankAttack` (0.8 from the default), `RhinoTankAttack` (0.75),
`GISelect` (0.85) and `GIAttack` (0.65). An offline EB1 mix shows the
difference in the shared mixer WAV: the cue log and the rendered frames stay
byte identical, while the isolated windows of default-volume events scale by
0.8 and the events with their own volume stay at 1.0.

```sh
OPENYR_GAMEDIR=/path/to/RA2 cargo test -p yr-app --test audio --locked -- --nocapture
OPENYR_GAMEDIR=/path/to/RA2 cargo test -p yr-rules --test retail --locked -- --nocapture
cargo run --release -- <gamedir> EB1.MMX --frames <dir> 300 600 --ticks 700
```

## Building damage sounds (#631)

Retail `RULESMD.INI` describes `[AudioVisual] BuildingDamageSound` as the
sound for a building damaged to half strength. It names `BuildingDamaged`,
which has five samples in `SOUNDMD.INI` (gdamag1a to gdamag1e).
Thirty registered buildings including `CAMISC01` set `DamageSound` to
`BuildingMetalDamaged` (bmetdama to bmetdamc). Four including the
`CAARMY01` army tent use the silent `Dummy` event.

### Health changes and occupied offices (#1243)

In a private offline skirmish, two conscripts entered an office. Pressing
D produced a centred 1.55 second announcement. In a separate run a hit
took the occupied office into red health. The group came out and the
same length announcement started alongside a 1.90 second effect panned
towards the building. With Voice at zero only the effect was audible.

For a controlled comparison, the rifle had no report and fired once
every 180 ticks. Two offices with 256 maximum health started at 129 and
65. Giving BuildingDamageSound the distinctive IFVTransform sample made
one start easy to identify on each colour change. Further hits within
yellow or red were silent. With ConditionRed set to 37.5 percent, a hit
on the occupied office starting at 97 triggered the effect and exit
together at the new threshold.

Setting the office's DamageSound to BuildingGarrisoned gave a different
result. Each of five hits within green and four within red started two
copies together. Neither test sound started on a colour change. A
barricade (CABARR01) with its usual BuildingMetalDamaged setting also
gave two starts on each of three hits. The first pair shared a balance
of -358 hundredths of a decibel and ran at 22491 and 19845 Hz. Dummy
suppressed the general sound.

OpenYR checks each surviving hit separately. A visible building without
an override plays one general effect when it crosses ConditionYellow or
ConditionRed, even if it crosses both at once. A building with an
override requests its pair only within a colour band. Both requests go
through the usual event limits. Repair above a threshold allows another
downward crossing. A lethal hit follows the destruction path. The base
warning and local evacuation announcement remain separate. The tests
cover these policies, including a save in flight. The trials did not
establish the result of every weapon, repair or simultaneous impact.

## Radar power transitions (#581)

Retail `RULESMD.INI` assigns `RadarOn` and `RadarOff` in `[AudioVisual]`.
In `SOUNDMD.INI` those events play `uradaron` at 55 percent and `uradarof`
at 70 percent. OpenYR submits the configured effect on the tick the local
radar panel starts opening or closing, including a reversal during animation.
A new audio scene takes its initial state from the sidebar, so opening a
checkpoint with powered radar does not replay the activation.

## MCV deployment (#707, #1262)

In the retail `RULESMD.INI` from `expandmd01.mix`, both `[AMCV]` and
`[SMCV]` set `DeploySound=PlaceBuilding`. The sidebar's `[AudioVisual]`
setting `BuildingSlam` names the same effect. OpenYR reads the vehicle's
`DeploySound` when deployment succeeds. A map can replace or silence it
independently of ordinary structure placement.

In a private Soviet skirmish I set ROT to 1, VoiceMove to MenuClick
and MoveSound to BuildingRepaired. Deploying played the 1.80 s engine
marker while the vehicle was still turning. The placement sound began
15.14 s later. Packing the yard with a ground order played the 0.27 s
reply first, then the engine marker 1.22 s later. The vehicle turned
on the spot before driving. This trial establishes the order of the
sounds. It does not give a fixed packing delay for other turn rates.

OpenYR now sends the vehicle's move reply when the simulation accepts
the ground order. The engine starts on the first steering or travel step
after [packing](skirmish-setup.md#packing-before-driving-1265). In the
three installed-data tests the reply played on tick 61 and the engine
started on ticks 90, 92 and 88 for the Allied, Soviet and Yuri vehicles.
A saved six-stage fixture has one reply at tick 21, a save at tick 28
and one engine start at tick 39 after reload.

The placement must be visible on the step that creates the structure
(#1018). In a staggered mobile opening on The Alamo, the computer placed
its hidden yard at tick 27 and the player placed a visible yard at tick 34.
The capture used to contain `PlaceBuilding` at both ticks. It now contains
one cue at tick 34. Turning and restoring a turn do not play that cue.

## Simultaneous sound effects (#496)

The retail `soundmd.ini` header defines `Limit` as the maximum number of
simultaneous instances of an event. The default is five. `GrizzlyTankAttack`
inherits it and `RhinoTankAttack` specifies three. Different samples from a
single event share the limit. Separate events can play the same sample.

OpenYR keeps active copies playing and drops an incoming effect at capacity.
Once a copy ends or is evicted, the next submission can use that slot. Zero
allows no copies. A missing or invalid event limit uses the default. Without
either limit, the mixer's 32-voice cap still applies. These admission rules
are native playback policy. Original interruption and priority behaviour
remain uncalibrated.

The match submits each weapon report, death sound and placement sound in
event order, including repeated effects on the same tick (#502). Unit
responses and EVA announcements retain their own cooldowns. The offline
cue log records submissions before the mixer applies limits.

## Missile orders and releases (#1453, #1454)

A direct attack asks the simulation which slot can attack that target.
When it selects the secondary, the crew uses `VoiceSecondaryWeaponAttack`
if present. The normal fallback and attack-move use `VoiceAttack`.
The group acknowledges the order once, even if a pair of missiles follows.

For each visible release, the weapon's `Report` takes precedence, including
an explicit empty value. When the field is absent on a resolved missile
launcher, OpenYR reads `AuxSound1` on the missile type in `RULESMD.INI`.
The camera pans the sound from the shooter. Reconstructing a flight on
load or cancelling a second shot emits no new release. The lookup uses
the match's launcher table. Older saves without it keep their weapon
reports. Ordinary aircraft spawners and garrison fire skip this fallback.

| Launcher | Target | Weapon | Missile | Release event |
| --- | --- | --- | --- | --- |
| V3 | Land | V3Launcher | V3ROCKET | V3Attack |
| DRED, VLAD | Land | DredLauncher | DMISL | DreadnoughtAttack |
| BSUB | Land | CruiseLauncher | CMISL | BoomerAttack1 |
| BSUB | Water | BoomerTorpedo | None | BoomerAttack2 |

The installed Boomer names the same event on the cruise weapon and the
missile. Each launch produces one sound. A land order selects
`BoomerAttackLandCommand` and a water order selects
`BoomerAttackWaterCommand`. In a controlled match the four missile
launchers still produced their impact reports after removal.

The other conventional sources in the installed definitions are the
deployed Guardian GI, the IFV with its default or Guardian GI weapon,
Apocalypse, Aegis, Intruder, Black Eagle, MiG, Patriot and Tech Outpost.
The shared trail also occurs on Hornet, ASW, PDPLANE and WEEDGUY slots.
Of 27 related entries, 24 resolve to 14 playable release events.
The drop and cluster weapons have no report. The Osprey collision event
in `SOUNDMD.INI` has zero volume and no samples. These checks establish
the configured events. Exact timing and spatial balance remain unmeasured.

## Impact sounds (#1447)

A weapon's `Report` plays when it fires. At contact the animation can
have a separate `Report` in `ARTMD.INI`. Both the image and sound use
the fired weapon's impact warhead and the same 25-point bands of damage
before armour. Each impact submits one effect even when several nearby
units take damage. Two arrivals on the same tick submit two effects.
The normal mixer limits still apply.

The match prepares a report for each band when loading its effects.
A missing entry stays silent and retains its place. Missing sources,
ambiguous weapon identifiers, non-positive damage, random EM effects
and reports longer than 128 bytes are skipped. No sprite draw or surviving
launcher is required. A saved flight can still play its report on arrival.
Reconstructing an impact that already happened does not play it again.

OpenYR checks the impact point against local battlefield sight and pans
the sound from that point even if the victim dies. The app uses the same
camera balance as other battlefield effects. Exact timing, attenuation
and audibility in the original game still need observation.

On EB1 the installed rules gave 261 distinct weapon references across
559 types, counting each weapon once per type. Of those, 71 selected a
report at their configured damage. All nine distinct reports resolved
to playable samples. The 27 references on the 17 types using missile
trails or spawned missiles include bombs, collision and transport slots.
The inventory checks configuration. Slot availability depends on the order.

| Firing weapon | Animation | Report |
| --- | --- | --- |
| V3Launcher, DredLauncher, CruiseLauncher | TWLT070 | Explosion09 |
| MammothTusk, Medusa, RedEye2 | EXPLOSML | Explosion13 |
| HoverMissile | XGRYSML2 | Explosion13 |
| HoverMissileE | XGRYMED1 | Explosion15 |
| Maverick | S_CLSN58 | Explosion14 |

Run the installed inventory and the authored stereo checks with these commands.

```sh
cargo test --release --locked -p yr-app --lib -- retail_impact_audio --nocapture
cargo test --release --locked -p yr-app --bin openyr -- impact_audio --nocapture
```

## Pitch variation (#604)

Retail `SOUNDMD.INI` describes `FShift` as a percentage change from the
recorded pitch. Both tank reports, `GrizzlyTankAttack` and `RhinoTankAttack`,
specify -10 to +10. Their 22,050 Hz samples can therefore play from 19,845
to 24,255 Hz. `DestroyerMoveStart` specifies -2 at both ends.
`GIAttack` and the retail defaults omit the key.

The offline flak track trials recorded 21,609, 21,829, 22,050, 22,270
and 22,491 Hz for EnterTransport (-2 to +2) and the middle three rates
for ExitTransport (-1 to +1). OpenYR chooses a whole percentage point
within the inclusive range and truncates the resulting frequency to
whole hertz (#1241). A single value gives a fixed rate. Reversed bounds or rates outside the positive 32-bit
range fall back to the configured default, then to the recorded rate.
Each sound bank has its own seeded generator. The live and offline
mixers keep the same rate for the lifetime of the voice. EVA and theme
music use their recorded rates. The original probability distribution
has not been measured.

## Effect priority at the voice cap (#516)

The retail `SOUNDMD.INI` header lists four priorities in ascending order.
`GIDie` is low, `GrizzlyTankAttack` inherits normal, `PowerPlantDie` is
high and `SniperAttack` is critical. OpenYR reads the names without regard
to case. A missing or unrecognised event priority uses the configured
default. If neither value resolves, the mixer uses normal.

At 32 active voices, the mixer finds the oldest effect at the lowest active
effect priority. An incoming effect can replace it at equal or higher
priority. Music, unit responses and EVA can always displace that effect.
Per-event limits are checked first. These admission and tie-breaking rules
describe native playback. Original-game interruption timing remains unverified.

## Device interruptions and recovery (#60)

The first output implementation discarded every CPAL callback error and
dropped the whole audio scene on the next simulation tick. A regression
test reproduced permanent silence from `ErrorKind::Xrun`. In CPAL 0.18.2,
the CoreAudio processor-overload listener reports that kind for an underrun;
the stream remains active. `DeviceChanged` also leaves a default-device
stream active after CoreAudio reroutes it. These backend behaviours are
documented in CPAL's `src/error.rs` and `src/host/coreaudio/macos/mod.rs`.
The earlier live-session logs did not retain the error kind, so their
precise trigger cannot be established retrospectively.

The callback now submits the original error through bounded channels.
Active-stream notices (`Xrun`, `DeviceChanged`, `RealtimeDenied`) keep the
stream and log at most once every five seconds. A separate fault slot
ensures repeated underruns cannot hide device loss. Device/host absence,
busy devices, invalidated streams, resource exhaustion and unclassified
backend errors close the old stream and retry the current default device.
The delay doubles from 500 ms to a maximum of eight seconds, and resets
after a successful open. Permission, unsupported configuration/operation,
invalid-input and unknown error kinds disable playback with their diagnostic;
they require correction and a session restart.

All device discovery, open, close, retry and diagnostic output happen on a
separate audio worker. The app only sends decoded playback commands with
`try_send`, or changes an atomic mute flag. The callback never logs or waits
to deliver its error. Dropping the audio handle disconnects the worker
without joining it on the app thread. Initial device absence follows the
same retry path, retaining the sound bank and scene for later playback.

Each replacement stream starts a fresh mixer at its newly queried sample
rate. The selected theme restarts from the beginning, mute and cumulative
callback counters survive, and effects/speech from the outage expire. If the
callback queue is full, the worker retries the latest theme selection.
The app-to-worker and worker-to-callback queues each hold at most 64
commands. Regression tests inject notices, disconnects and busy devices,
check retry deadlines and permanent failures, and hold device discovery
blocked while the app submits commands and changes mute.

An opt-in test opens real CoreAudio output, plays the retail theme, injects
a disconnect through the worker's fault mailbox, opens a replacement,
checks muted callbacks, then checks signal after unmuting:

```
cargo test -p yr-app --lib native_output_recovers_and_preserves_mute -- --ignored --nocapture
```

This test plays audio and requires the retail install and an output device.
The injected disconnect verifies native reopen and callback delivery; it
does not establish physical unplug or Bluetooth behaviour.

## Unit movement (#932)

The installed rules give MTNK separate VoiceMove and MoveSound events.
In SOUNDMD.INI, GrizzlyTankMoveStart has three samples, random selection,
a 0 to 400 ms pre-delay and volume 40. AMCV has a single start clip. E1
has no MoveSound on this install. OpenYR uses the map-merged definitions.

A group order submits one voice response. In two offline Flak Track
reversals with an immediate marker for MoveSound, the marker began
within 0.05 seconds of the reply. Stop cancelled travel. The marker
kept the same pan until it finished (#1260). With the installed engine
samples, the reply began at 9.32 s, Stop sounded at 9.55 s and the
delayed engine started at 9.69 s. Its pan stayed at +377.

OpenYR starts the configured delay at the first visible steering step
of a drive order or at the first displacement on an aligned route.
Attack-move and pursuit update the destination as targets change.
For a tracked vehicle using field timing, a change of hull heading
with a driving destination starts the same delay (#1575). Turning to
fire at a target already in range has no driving destination.

An authored reversal at 15 ticks per second starts turning at tick 6
and first changes position at tick 37. With no delay, the mixer plays
the test tone on ticks 6 to 8 for all three orders. This checks the
orders against each other. The offline trials above covered ordinary
movement only.

A [turn after Stop](rules.md#vehicle-movement-885-to-888) keeps the
existing sound. A vehicle can also turn to unload (#1258).
A bend keeps the trip active. Stopping, losing sight or removing the unit
releases its loop. Restoring an active trip skips the start effect.
An MCV that packs with a ground order gets its move response on the
order tick. The first steering step triggers `MCVMoveStart` once, even
if the vehicle started turning on the tick it appeared (#1035).
The initial audio scene suppresses this start for an existing route.

The factory ramp is a trip even when the vehicle has no player order.
At the starting cell the first movement cue is still due. After the
vehicle moves, a lane turn or reload keeps the same trip (#1213).
On The Alamo, loading at tick 12 used to add an engine start on tick 13
and turning on the ramp added another at tick 29. The Allied test now
expects one departure at tick 4.

Both mixers count the delay in output frames. Invalid ranges and delays
above ten seconds fall back to immediate playback.

The installed-bank test
mutes music and speech, verifies silence before travel and checks for
non-zero stereo output afterwards. Its cue log records submission ticks
before the sample delay.

## Movement and radio sequences (#938, #939)

[VERA20K's public audio checklist](https://github.com/YuriPlanet/vera20k/issues/2717)
suggested testing sample selection, unit responses and loops separately.
The observations below come from OpenYR reading a local installation.
No VERA20K code or executable was used. These tests check our interpretation
of the data. They do not establish exact timing in another engine.

The installed aircraft movement response has 18 entries. Seven opening
radio clips precede four voice samples and seven closing clips. The event
declares both groups as seven. Treating all entries as alternatives let
an order play a click without a voice. The associated movement loop has
seven clips with three openings, three sustained sounds and one ending.
A ground vehicle with a plain three-sample start event still draws one
sample for each departure.

For a response or movement loop, a control token enables its corresponding
group. A missing count defaults to one. OpenYR checks both counts against
the list before splitting it. An empty or unplayable middle group silences
the event. Missing edge clips leave a playable middle intact. Each group
selects independently. The cue log names the middle sample.

The mixer keeps all phases in one voice. A replacement order response interrupts
the whole sequence. Only the middle clip repeats during travel. A visible
stop plays the ending once if playback began. A trip already in progress
skips the opening on load or entry into sight. Removal and loss of sight
cancel the voice without playing the ending. The mixer scales playback
rate when neighbouring clips have different sample rates.

The authored tests use distinct constant levels at 1, 2 and 4 kHz to
check the mixed frames. A separate test routes a move through the installed
sound bank, mutes speech before stopping, and checks the output returns
to silence. Spatial attenuation and exact audible comparisons remain open.

## Promotion sounds (#1785)

The [ModEnc veterancy description](https://modenc2.markjfox.net/Veterancy)
pairs promotion to veteran with `UpgradeVeteranSound` and promotion to
elite with `UpgradeEliteSound`. OpenYR resolves both names from
`[AudioVisual]` in the current rules through the effects bus. A missing
key or sample stays silent.

The audio scene observes local rank changes at simulation ticks, including
occupants and deployed structures. It requests one cue for the resulting
rank. A direct jump to elite plays the elite cue once. The initial
observation, which also covers loading a save, seeds the ranks silently.
Capturing or creating an already-ranked object also seeds its rank.
No promotion history enters the simulation or save. The local-player
scope and centered playback have not been compared with the original.

## Force Shield sounds and announcer (#687)

Installed `RULESMD.INI` assigns `StartSound=ForceShieldStarting` and
`SpecialSound=ForceShieldFading` on `[ForceShieldSpecial]`, and
`ForceShieldPlayFadeSoundTime=75` in `[General]`. `SOUNDMD.INI` maps those
events to `sforceon` and `sforceof` at 90 percent volume. `EVAMD.INI` maps
`EVA_ForceShieldReady` to `ceva132`, `csof132` and `cyur132`, and
`EVA_ForceShieldActivated` to `ceva133`, `csof133` and `cyur133` for the
Allied, Russian and Yuri voices.

OpenYR resolves these names from merged rules without hard-coding the
superweapon or sound event names. Only the player's own Force Shield makes a
sound. That another owner's shield stays silent is an assumption.
`EVA_ForceShieldReady` queues once when the player's shield finishes charging
and does not replay when loading a match whose shield is already ready.
Firing queues `EVA_ForceShieldActivated` once and plays `StartSound` once
panned at the target cell when that cell is in sight. Following the
[Ares Force Shield page](https://ares-developers.github.io/Ares-docs/new/superweapons/types/protect.html),
`SpecialSound` plays once when `ForceShieldPlayFadeSoundTime` frames of cover
remain on a visible player building (even when multiple buildings are covered),
and resumes accurately after loading a save from earlier in the cover window
without replaying if loaded at the fade tick itself. Missing rules or missing
samples stay silent.

Exact original-game timing, spatial attenuation, and whether another owner's
visible Force Shield plays positioned sound effects in stock Yuri's Revenge
have not been measured against the original game.
