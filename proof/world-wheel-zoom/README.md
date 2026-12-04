World wheel zoom round trips (#638)

The baseline terminal recording shows 12 pairs of opposite wheel steps
shrinking 100 percent zoom to about 88.6 percent. The native pointer-handler
regression keeps the same pairs at the starting zoom.

The 640x480 shared-compositor frames use an authored grid.

- zoom-01-start.png shows the initial 100 percent zoom.
- zoom-02-one-step-in.png shows 110 percent zoom after one upward line.
- zoom-03-round-trip.png shows 100 percent zoom after the 12 pairs.

Each JSON receipt records the native viewport, zoom, camera and input
sentinels. The terminal check covers three sizes, equivalent line and pixel
deltas, both zoom limits and sidebar wheel ownership.
