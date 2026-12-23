(FluutCAM 0.2.0-beta.2)
(Project: Reference suite)
(Post: fluut/pathpilot)
(Layers: fluut/gcode@1.11, fluut/linuxcnc@1.7, fluut/pathpilot@1.0)
(Post hash: sha256:5dc6297cdf47783948f1716f75c4382662e17de1ddb8155c32c44c86fd636135)
(Tool 3 of 3: T1 6 mm flat)
(Follows T2: 5 mm drill)
G21
G17 G40 G49 G80 G90 G91.1 G94 G97
G64 P0.000394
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
