Battle chooser keyboard focus after an abandoned click (#634)

The baseline terminal recording shows Enter opening Single Player after an
abandoned Use Map click. The passing run accepts the selected map after
either an off-button release or a keyboard interruption of a held press.

- chooser-keyboard-01-after-abandoned-click.png shows the highlighted
  Alternate Battle row after the off-button release.
- chooser-keyboard-02-enter-accepts-map.png shows Skirmish after Enter.

The 1280x800 frames come from the shared compositor with a synthetic map row
and preview. The terminal recording covers three window sizes and also
verifies complete Use Map and Cancel clicks.
