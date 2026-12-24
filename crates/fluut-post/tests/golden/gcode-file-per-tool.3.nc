(FluutCAM 0.2.0-beta.3)
(Project: Reference suite)
(Post: fluut/gcode)
(Layers: fluut/gcode@1.12)
(Post hash: sha256:594d03e915dd1fd4dfdb4aa98148d4e780297716ab8868d2998b635f76247098)
(Tool 3 of 3: T1 6 mm flat)
(Follows T2: 5 mm drill)
(File 3 of 3)
(Moves in machine coordinates: home the machine before you run this)
G21
G17 G40 G49 G80 G90 G94
(Top)
G54
S20000 M3
M7
(Finish)
G53 G0 Z0
G0 X0 Y0
G0 Z25
(Check clamps)
M1
G53 G0 Z0
G0 X0 Y0
G0 Z25
G0 Y20 Z5
G1 Z-0.5 F400
G1 X20 F1500
G4 P2
G0 X20 Y20 Z25
M0
M9
M5
M30
