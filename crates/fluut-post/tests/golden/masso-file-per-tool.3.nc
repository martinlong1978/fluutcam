(FluutCAM 0.2.0-beta.2)
(Project: Reference suite)
(Post: fluut/masso)
(Layers: fluut/gcode@1.11, fluut/masso@1.0)
(Post hash:)
(sha256:acb33b51e1ce1db57965290752631db112bbd7401535e89ddccf37cb898dd516)
(Tool 3 of 3: T1 6 mm flat)
(Follows T2: 5 mm drill)
G21
G17
G40
G80
G90
G94
(Setup: Top)
G54
S20000 M3
M7
(Toolpath: Finish)
G0 Z25
G0 X0 Y0
(Note: Check clamps)
M1
S20000 M3
G0 Z25
G0 X0 Y0
G0 Y20 Z5
G1 Z-0.5 F400
G1 X20 F1500
G4 P2000
G0 X20 Y20 Z25
M0
M9
M5
M30
