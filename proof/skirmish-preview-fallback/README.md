Skirmish preview fallback regression (#628)

The baseline recording shows the old preview worker return an invalid
PreviewPack diagnostic for a map with renderable terrain. The verification
recording uses the actual front menu and Battle chooser workers.

The fallback compositor exports these 1280x800 frames with authored test data.

- thumbnail-01-generated-skirmish.png shows the generated terrain in Skirmish.
- thumbnail-02-generated-chooser.png shows the same preview ready in the chooser.
- thumbnail-03-unavailable-terrain.png shows the error for a map whose terrain
  cannot render. The Use Map action stays disabled for that entry.

The generated pixels match the same map without a thumbnail. An independent
map with a valid thumbnail keeps its authored pixels. The test checks the
initial credit override, start availability and the protected save bytes.
