# Skirmish preview recovery

The 1280x800 frames come from the shared compositor in the native menu
regression with an authored Battle packet and a 2x2 map thumbnail.

1. The missing current map triggers a diagnostic. Return offers another
   Battle map.
2. The chooser loads the alternate preview. Use Map becomes available.
3. The accepted map appears in Skirmish. No match has started.

The terminal recordings show the baseline diagnostic returning to Single
Player and the corrected route, including cancellation and preservation of
the active save target. The fixture includes no retail game files or
decoded assets. These captures establish compositor and handler behavior on
Linux. Actual desktop input and retail artwork were unavailable.
