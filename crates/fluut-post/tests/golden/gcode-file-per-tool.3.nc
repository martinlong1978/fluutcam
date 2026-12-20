(FluutCAM 0.2.0-beta.2)
(Project: Reference suite)
(Post: fluut/gcode)
(Layers: fluut/gcode@1.10)
(Post hash: sha256:3cfa4a727c97e7df202f0ff9be33e1b6cbbb9e5a39bc65faa7457b1992801cc4)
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
