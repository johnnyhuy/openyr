Battle map scrollbar regression (#621)

The terminal recordings use the native pointer handlers. The baseline keeps
the old drag calculation and stops at row 1. The fix reaches row 0 for all
nine combinations of catalog length and window size.

The PNGs come from the fallback compositor at 1280x800 with 91 authored map
labels. The receipts give the top and selected rows (zero-based).

- chooser-01-before.png shows row 37 at the top.
- chooser-02-first-page.png shows row 0 after dragging to the track's top.
- chooser-03-last-page.png shows row 73 at the top after dragging down.

The same map stays selected. These frames contain fallback text and geometry.
Retail scrollbar art, game data and desktop input were unavailable.
