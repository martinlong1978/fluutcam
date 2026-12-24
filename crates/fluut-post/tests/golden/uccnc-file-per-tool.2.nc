(FluutCAM 0.2.0-beta.2)
(Project: Reference suite)
(Post: fluut/uccnc)
(Layers: fluut/gcode@1.12, fluut/uccnc@1.0)
(Post hash:)
(sha256:6a85471fd4962927aa89155e0e3a5eb8aa53cc607d3416c7004856a234068ef5)
(Tool 2 of 3: T2 5 mm drill)
(Follows T1: 6 mm flat)
(File 2 of 3)
(Moves in machine coordinates: home the machine before you run this)
(Unit G21: G21 is mm, G20 is inch. UCCNC must be set up in it)
(Dwells in ms: UCCNC must not be set to dwells in seconds)
G94
G17 G40 G49 G80 G90
(Setup: Top)
G54
S2500 M3
M8
(Toolpath: Holes)
G53 G0 Z0
G0 X50 Y0
G0 Z25
G0 Z2
G99 G81 Z-6 R2 F150
X60
G80
G0 X70 Y0 Z2
G99 G83 Z-6 R2 Q2.5
X80
G80
G0 X90 Y0 Z2
G99 G73 Z-6 R2 Q2
G80
G0 X100 Y0 Z2
G99 G82 Z-6 R2 P500
G80
G0 X110 Y0 Z2
G99 G85 Z-6 R2
G80
G0 X120 Y0 Z2
G1 Z-6
G1 Z2
G0 Z25
M9
M5
M30
