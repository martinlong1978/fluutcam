(FluutCAM 0.2.0-beta.2)
(Project: Reference suite)
(Post: fluut/gcode)
(Layers: fluut/gcode@1.9)
(Post hash: sha256:675d8c0cf828f92a131085663976787db5ae9da5e8178b8282e3be5d5727081b)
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
