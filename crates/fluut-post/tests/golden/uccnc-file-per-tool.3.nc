(FluutCAM 0.2.0-beta.2)
(Project: Reference suite)
(Post: fluut/uccnc)
(Layers: fluut/gcode@1.10, fluut/uccnc@1.0)
(Post hash:)
(sha256:8ba966e2536d2aed2fdf49c095ac7750147d43fe3fc888e1e3150b41546d2898)
(Tool 3 of 3: T1 6 mm flat)
(Follows T2: 5 mm drill)
(Unit G21: G21 is mm, G20 is inch. UCCNC must be set up in it)
(Dwells in ms: UCCNC must not be set to dwells in seconds)
G94
G17 G40 G49 G80 G90
(Setup: Top)
G54
S20000 M3
M7
(Toolpath: Finish)
G0 X0 Y0 Z25
(Note: Check clamps)
M0
S20000 M3
G0 X0 Y20 Z5
G1 Z-0.5 F400
G1 X20 F1500
G4 P2000
G0 X20 Y20 Z25
M0
S20000 M3
M9
M5
M30
