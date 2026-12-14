# Asset VFS: engine lookup order

`crates/yr-assets` presents a YR install as one file namespace, the way
`gamemd.exe` does: a filename resolves to the **first** source that holds it.
`mix-dump vfs <gamedir> [--theater <name>] [file...]` prints the cascade and
where each file comes from.

## Order (YR 1.001)

1. **Loose files** in the game directory. These are checked first, so a
   loose `rulesmd.ini` overrides every archive (community-documented: "Lastly, it
   reads any files loose in the RA2 directory, again overriding").
2. `LANGMD.MIX`, `LANGUAGE.MIX`
3. `EXPANDMD99.MIX` … `EXPANDMD00.MIX`, higher numbers first
4. `RA2MD.MIX`, `RA2.MIX`
5. `CACHEMD`, `CACHE`, `LOCALMD`, `LOCAL`, `AUDIOMD`
6. `ECACHE*.MIX`, then `ELOCAL*.MIX` (alphabetical ascending, as listed by
   the file system)
7. `CONQMD`, `GENERMD`, `GENERIC`, `ISOGENMD`, `ISOGEN`, `CONQUER`,
   `CAMEOMD`, `CAMEO`
8. `MAPSMD03`, `MULTIMD`, `THEMEMD`, `MOVMD03`
9. Not in ModEnc's table but present in retail and needed for their contents:
   `AUDIO`, `NTRLMD`, `NEUTRAL`, `LOADMD`, `LOAD`
10. Theater archives (`set_theater`), in this order: YR tile set, RA2 tile set, YR art,
    RA2 art, per-theater extras. For snow that is `ISOSNOMD`, `ISOSNOW`, `SNOWMD`,
    `SNOW`, `SNO`. Absent candidates are skipped; retail has no
    `TEMPERATMD.MIX`.

Nested archives are themselves resolved through the cascade. `CACHEMD.MIX`
mounts from inside `RA2MD.MIX`, and `AUDIOMD.MIX` from inside `LANGMD.MIX`.

Source for steps 2 to 8: ModEnc "MIX" (loading hierarchy table and notes,
including ECACHE ordering in RA2/YR). Vanilla YR ranks `LANG*.MIX` above
`EXPANDMD##`; Ares reverses that, and this VFS follows vanilla.

Each mount builds its lookup table from the parsed archive offsets in a
linear pass (#793). A repeated ID keeps its first index record, as in direct
MIX lookup. The index excludes ranges outside the declared body (#795),
including when the archive is nested. An invalid first record leaves the
ID absent in that mount, so lookup can continue through the cascade.

The loose and add-on scanners map nonempty regular files. The shared opener
checks the opened handle as well as the directory entry (#860). On Unix it
uses a nonblocking open and skips a final-component symlink. Entries that
disappear during enumeration or open as nonregular files are skipped, so
lookup can continue through the archive cascade.

## Cancellation during menu loads

The menu preview, saved-map lookup, session and raster/sprite paths check
Cancel at every 64th loose directory entry (#789). Cancellation drops the
partially opened namespace and releases its mappings. A retry opens the
same asset sources in the existing lookup order. Opening the base cascade
also checks before each available MIX and every 256 entries during mount
index construction (#791). Theater mounts use the same checkpoints (#800).
A cancelled theater switch restores the previous mounts in order.
Installed add-ons check Cancel every 64 directory entries, before handling
each sorted pack candidate and every 64 INI lines (#802). A cancelled open
releases partially loaded pack assets and patches. An individual mapping,
pack sort, patch merge or MIX parse can finish before the next checkpoint.

## OpenYR add-on packs

Place original `.shp`, `.vxl`, `.hva` and `.pal` files directly in
`<gamedir>/addons/<pack>/assets/`. Asset names match without regard to ASCII
case. Each pack must use distinct asset names. Pack directories are sorted by
name and a later pack wins when two packs supply the same asset. Loose files
in the game directory take priority over packs, and packs take priority over
archives. Restart OpenYR after changing pack files.

Optional `rulesmd.ini` and `artmd.ini` files go directly inside the pack
directory, alongside `assets/`. Pack INI filenames, section names and keys
match without regard to ASCII case. Use one file per INI name in each pack.
Patches merge into the selected base INI, including a loose copy when present.
Later packs override earlier values for the same key. Map rules apply after
the pack rules. For a new unit, give it a unique key in the relevant type list
and add its rules and art sections. An existing list key replaces its value.

`mix-dump vfs <gamedir> <asset>` shows the source directory of the winning
file. `mix-dump rules <gamedir> <unit>` shows the effective type with pack INIs
applied.

### Build a sample vehicle

The Patchcrawler example generates a tracked vehicle and a pulse weapon.
Its INIs and original pixel artwork are defined in the example source.
Run this from the OpenYR checkout with the path to your existing install.

```sh
cargo run --locked -p yr-app --example patchcrawler -- "/path/to/RA2"
cargo run --locked -p yr-app --bin openyr -- "/path/to/RA2" EB1.MMX
```

In the American sandbox, open the Vehicles tab and queue Patchcrawler from
the War Factory. Select it after it rolls out and issue an attack order.
The example creates `addons/patchcrawler` and refuses to replace an
existing directory. Move that directory out of `addons`, then start a
fresh match to return to the original roster.

To author another buildable vehicle, start with the example's rules and art.
Use a unique `[VehicleTypes]` key and type ID, and define the vehicle's
`Owner=`, `TechLevel=`, `Cost=` and `Prerequisite=`. Use `Primary=` to
reference the pack's weapon section, and `Warhead=` to reference the damage
table. Put the sprite under `assets/` using the art ID as its filename.
Set `Cameo=` in the vehicle's art section and supply that SHP to give it
a visible button in the Vehicles tab.
Vehicles appear after the built-in entries for eligible countries. A map
that replaces a pack's type-list entry can remove it from the catalogue.
Keep the pack installed to load a save made with its vehicle in the
catalogue.

### Try the Tideline vehicle pack

```sh
cargo run --locked -p yr-app --example tideline -- "/path/to/RA2"
cargo run --locked -p yr-app --bin openyr -- "/path/to/RA2" EB1.MMX
```

In the American sandbox, queue the Silt Skimmer, a Grizzly and the
Levee Carrier from the War Factory. The Skimmer costs 550 credits and trades
armour and range for speed. The Carrier costs 1,050 credits and trades speed
and firing cadence for range and heavier shots. Both have original sprites,
sidebar art and a shared projectile sprite generated from the example source.
The installer creates `addons/tideline` and refuses to replace it. Move that
directory out of `addons` and start a fresh match to remove both vehicles.

## Retail verification

`crates/yr-assets/tests/retail.rs` against the local install:

| File | Resolves from | Note |
|---|---|---|
| `RULESMD.INI` | `EXPANDMD01.MIX` (743,215 B) | shadows the 1.000 copy in `RA2MD.MIX/LOCALMD.MIX` (742,958 B, 102 lines differ) |
| `SOUNDMD.INI` | `EXPANDMD01.MIX` | 1.001 patch |
| `RA2MD.CSF` | `LANGMD.MIX` | |
| `UNITTEM.PAL` | `RA2.MIX/CACHE.MIX` | |
| `CEVA060.WAV`, `AUDIO.BAG` | `LANGMD.MIX/AUDIOMD.MIX` | YR's 37.6 MB bank shadows RA2's 17.6 MB `AUDIO.BAG` |
| `CLEAR01.TEM` | `RA2.MIX/ISOTEMP.MIX` | only with the temperate theater set |
| `GACNST.SHP` | `RA2.MIX/SNOW.MIX` | only with the snow theater set |

Opening the full install (memory-mapped, 27 mounts) takes about 0.4 s.

## Known gaps

- **Side archives** (`SIDEC01.MIX`, `SIDEC02.MIX`, `SIDEC02MD.MIX`, `SIDENC0x.MIX`) hold
  per-faction sidebar/UI art under identical names, so they must be selected
  by side and not mounted together. The Allied sidebar now reads
  `SIDEC01.MIX` in a separate UI namespace (`docs/formats/sidebar.md`).
  Allied, Soviet and Yuri sidebar archives load by requested side. The Yuri
  `SIDEC02MD.MIX` entries are fully hash-named (`docs/formats/menus.md`).
  A Yuri skirmish can start, produce, deploy the slave miner, pack that
  refinery back up, and save. The deployed refinery releases `SLAV` to
  gather. The Yuri sidebar resolves missing names in `SIDEC02.MIX` for
  the production controls, retaining the expansion radar and its palette
  (#1007). Mind control is still unsupported.
- **Per-file exceptions.** ModEnc notes the engine expects some files only
  from specific archives (e.g. `unit*.pal` from cached mixes, not
  `EXPANDMD##`). The VFS applies one global order; exceptions will be added
  when the renderer/loader hits them.
- RA2-only content (`MAPS01/02`, `MULTI`, `THEME`, `MOVIES01/02`) is not
  mounted; YR's table does not list it.
