(FluutCAM 0.2.0-beta.4)
(Project: Reference suite)
(Post: fluut/masso)
(Layers: fluut/gcode@1.12, fluut/masso@1.0)
(Post hash:)
(sha256:ce5baf0176a28e4c4223e43c1a8ca20cd669feaa816751c3a31cdc007470e9d5)
(Tool 2 of 3: T2 5 mm drill)
(Follows T1: 6 mm flat)
(File 2 of 3)
G21
G17
G40
G80
G90
G94
(Setup: Top)
G54
S2500 M3
M8
(Toolpath: Holes)
G0 Z25
G0 X50 Y0
G0 Z2
G99 G81 X50 Y0 Z-6 R2 F150
X60
G80
G0 X70 Y0 Z2
G99 G83 X70 Y0 Z-6 R2 Q2.5
X80
G80
G0 X90 Y0 Z2
G99 G73 X90 Y0 Z-6 R2 Q2
G80
G0 X100 Y0 Z2
G99 G82 X100 Y0 Z-6 R2 P500
G80
G0 X110 Y0 Z2
G1 Z-6
G1 Z2
G0 X120
G1 Z-6
G1 Z2
G0 Z25
M9
M5
M30
