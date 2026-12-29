# Bink metadata and native menu playback

`yr-formats::BinkFile` parses Bink 1 metadata and frame packet ranges without
I/O or codec work. `yr-app::movie` uses the separately licensed
`infinitier_bik_decoder` Cargo dependency for video decoding. Its version and
attribution are in [the dependency notes](../third-party.md). Decoder source
is not copied into this repository.

## Retail observations

The 2026-11-01 scan validates all 146 Bink entries in the 16 retail archives.
The header has a BIK signature and revision, a file size excluding the first
eight bytes, frame count, maximum packet size, repeated count, dimensions,
rational frame rate, flags and audio-track count. Tracks precede the frame
index. Index low bits mark keyframes; adjacent offsets bound packets and the
terminal offset matches EOF. Counts and ranges are checked against the input
before allocating either table. No compressed payload is copied by this parser.

The field interpretation was checked against the retail bytes and
[Mike Melanson's format observations](https://multimedia.cx/bink-format.txt),
with the updated [container description](https://wiki.multimedia.cx/index.php/Bink_Container).
Revision b and Bink 2 are outside this parser's scope. Unknown header fields
are not used as allocation sizes.

The menu's `LANGMD.MIX/RA2TS_L.BIK`, ID `33665128`, is BIKi, 7,185,136 bytes,
632x570, 431 frames, 15/1 fps, zero flags and zero audio tracks. Its first
packet begins at byte 1772. The encoded maximum packet is 49,984 bytes.
The declared duration is 431/15 seconds. Menu music is separate: the retail
`THEMEMD.INI` INTRO section selects the sample through SoundBank.

All 232,895,160 decoded YUV bytes match FFmpeg 8.1.2. Both streams have SHA-256
`08d017092b70bd3b9d679abbec6c0d12421be125862ee211111c7b4a3247b559`.
The retail test can repeat this comparison with `OPENYR_BINK_ORACLE` pointing
to independently decoded planar YUV420 data. `OPENYR_BINK_RGB_ORACLE` adds an
RGBA comparison from the same input.

The retail movie test reads `OPENYR_GAMEDIR` when set (#448). A missing
configured directory fails the test. With the variable unset, the test uses
the standard home installation and skips when that directory is absent.

## Display conversion and scheduling

The decoder's generic RGB mode leaves limited-range black/white levels
unexpanded. The native menu reads the verified planes and uses nearest chroma
sampling with separate signed BT.601 contributions truncated toward zero
(#136). The front compositor then packs RGB565. Fourteen visible movie phases
match original renderer capture fingerprints exactly; the captured sequence
and compatible integer matrix are in the [oracle observations](front-animation-oracle.md).
The comparison against all 431 independently decoded YUV/RGB frames remains
separate from this original display check. Captured-frame agreement does not
calibrate original playback cadence or prove uncaptured original phases.
The standard FFmpeg RGBA reference remains unmodified. Separate-term
truncation differs by at most four raw channel levels for Y>=16. For Y<16,
the observed luma clamp can add up to `ceil((16-Y)*255/219)` levels before
channel clipping. The full-clip checker enforces that per-pixel signed bound
with the four-level rounding allowance, and requires exact alpha. Two traces
found a maximum raw difference of 15 at Y=4, while ordinary-luma maximum error
is four. The original packed-frame fingerprints remain exact checks.
Packed black/white and truncated-plane checks also run without retail data.

Playback runs on a worker. The compressed clip is held once, the decoder keeps
its dependent-frame state, and a single pending frame replaces older pending
results. The UI owns only its current frame. No whole decoded movie is cached.
A rational deadline from the start instant avoids per-frame rounding drift;
decoding continues sequentially when the UI stalls. Looping rebuilds the
codec from frame zero. Cancellation wakes the deadline wait and joins the
worker; spurious wakeups do not advance the clock. Decoder errors become a
recoverable menu message.

The native menu checks the 16 MiB compressed input limit on the mounted
slice before taking ownership of the clip (#854). It applies its 30,000-frame
budget before the parser allocates the index. The inspection parser still
supports the full frame range allowed by the input file. Before codec
construction, the menu also limits each canvas dimension to 1024 and the
rate to 1-60 fps. It accepts BIKi without audio/scaling/alpha flags. Other
movie classes require a separate playback policy. Authored checks cover
the frame budget, valid packet lookup at the limit and the front-menu
recovery dialog for an oversized clip.

`OPENYR_FRONT_PROOF` exports sampled source and native composite frames.
Adding `OPENYR_FRONT_VIDEO=1` exports all 431 native compositions for a proof
video at the declared 15 fps. These are shared-renderer captures, not a desktop
recording. Keep every derived image/video outside git.

## Asynchronous movie-error recovery

A front-menu decoder error that opens a new dialog uses the normal app
modal transition (#288, #96). An error during Loading returns to Main,
cancels active load work and drops its queued replacement. Late preview/load
results and progress cannot dismiss the error or restart Loading. Held keys,
modifiers and pointer tracking are cleared before acknowledgement.
From Single Player, Return restores Single Player and cancels the held click
so a fresh Load or Skirmish action is required (#1672).
From the Exit confirmation, Return restores the prompt (#1676). A release
from the interrupted Confirm click and repeats of the acknowledgement key
leave the prompt open. Escape declines it, and a fresh Confirm action exits.
The shared handler test exercises 640x480, 800x600 and 1280x800.
The test uses a `usize` button index, so its pointer path compiles on both
Rust 1.100.1 and 1.101.0 (#1705).
If Skirmish setup is already open, Return resumes that setup with its edited
values and prepared preview (#1661).
From the Battle chooser, Return restores the selected row, list position
and any ready preview (#1663). A fresh Use Map action commits the selection.
From the front Load or Delete list, Return restores the selected save and
scroll position (#1665). If the error interrupts confirmation, Return also
restores that list and requires a fresh Load or Delete request (#1667).
From front Options, Keyboard or Controls, Return resumes the same page with
applied settings intact. An interrupted drag, click or key capture ends when
the diagnostic opens (#1669).
If a diagnostic is already visible, the decoder error appends to it and
preserves its Return control and reading position (#1289).

Asset-independent tests run the actual Movie decoder on the existing 56-byte
synthetic malformed BIKi container, then deliver controlled load-channel success,
error and progress results. They cover three framebuffer sizes, queued retry
cancellation, stale input and deliberate Enter back to Main.
`OPENYR_MOVIE_RECOVERY_PROOF=<directory>` exports shared fallback-compositor
frames and state receipts without retail assets or a Session. These checks do
not establish retail match reconstruction, successful movie playback, original
error-dialog parity or physical Mac/Retina delivery. Movie decoding, playback
timing, simulation and save formats are unchanged.
