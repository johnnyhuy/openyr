Battle load retry feedback (#630)

These four 800x600 frames come from the shared compositor with fallback art.
Each pair captures the same request before and after the cancelled worker
releases its slot.

- fresh-waiting.png and fresh-preparing.png show a fresh Skirmish retry.
- saved-waiting.png and saved-preparing.png show a saved-match retry.
- baseline.typescript records the old renderer drawing identical frames.
- verification.typescript records both retry routes at three sizes and checks
  that Escape still returns to the originating page.

The cancelled worker is controlled by a test channel. The replacement uses
the native loading worker and is cancelled without starting a match.
