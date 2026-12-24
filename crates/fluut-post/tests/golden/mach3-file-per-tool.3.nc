(FluutCAM 0.2.0-beta.2)
(Project: Reference suite)
(Post: fluut/mach3)
(Layers: fluut/gcode@1.11, fluut/mach3@1.0)
(Post hash: sha256:b5f6f2398f66736ba1912c41f766eef5c107ab81cbc5745b4e575e0dcfebff2a)
(Tool 3 of 3: T1 6 mm flat)
(Follows T2: 5 mm drill)
(Moves in machine coordinates: home the machine before you run this)
G21
G17 G40 G49 G80 G90 G94
G91.1
(Dwells in seconds: G04 Dwell param in Milliseconds must be off)
(Setup: Top)
G54
S20000 M3
M7
(Toolpath: Finish)
G53 G0 Z0
G0 X0 Y0
G0 Z25
(Note: Check clamps)
M1
S20000 M3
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
