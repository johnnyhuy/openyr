Long Skirmish name editing (#636)

The two 1280x800 fallback compositor frames show a focused synthetic name
before and after appending Z. The two-dot marker identifies the hidden prefix.

- skirmish-name-01-before.png shows the visible suffix before the edit.
- skirmish-name-02-appended.png shows the new final character.
- baseline.typescript and verification.typescript show the old and new behavior.

Native handler checks cover both player rows at three sizes. Backspace restores
the previous visible suffix. The test also checks the complete edited name
and preserves the other participant's name.
