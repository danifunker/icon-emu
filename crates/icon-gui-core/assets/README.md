# The desktop apps' icon set

Line art on a 24-point grid (stroke 1.75, round joins, black on transparent),
in the style of IRIS's set; several (capture, full-screen, hard-disk,
network, properties, sidebar, folder, trouble, refresh, up) are IRIS's own
drawings. `controller::chrome::Icon::svg` and `Glyph::svg` bake them into
icon-gui-core, so every shell that draws SVG (the GTK app, with resvg) uses
the same glyphs. Shapes are masks: only the alpha counts, and the shell
paints them in the widget's own colour.
