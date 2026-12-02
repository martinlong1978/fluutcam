(FluutCAM 0.2.0-beta.2)
(Project: Reference suite)
(Post: fluut/gcode)
(Layers: fluut/gcode@1.2)
(Post hash: sha256:f93e8413151fdbda117e7029f261d39a17b57dc353a5fdbee549d7a3c8b3a48b)
(Tool 3 of 3: T1 6 mm flat)
(Follows T2: 5 mm drill)
G21
G17 G40 G49 G80 G90 G94
(Top)
G54
S20000 M3
M7
(Finish)
G0 X0 Y0 Z25
(Check clamps)
M1
G0 X0 Y20 Z5
G1 Z-0.5 F400
G1 X20 F1500
G4 P2
G0 X20 Y20 Z25
M0
M9
M5
M30
