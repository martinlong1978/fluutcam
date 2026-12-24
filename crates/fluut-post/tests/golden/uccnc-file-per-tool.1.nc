(FluutCAM 0.2.0-beta.3)
(Project: Reference suite)
(Post: fluut/uccnc)
(Layers: fluut/gcode@1.12, fluut/uccnc@1.0)
(Post hash:)
(sha256:6a85471fd4962927aa89155e0e3a5eb8aa53cc607d3416c7004856a234068ef5)
(Tool 1 of 3: T1 6 mm flat)
(First tool)
(File 1 of 3)
(Moves in machine coordinates: home the machine before you run this)
(Unit G21: G21 is mm, G20 is inch. UCCNC must be set up in it)
(Dwells in ms: UCCNC must not be set to dwells in seconds)
G94
G17 G40 G49 G80 G90
(Setup: Top)
G54
S18000 M3
M8
(Toolpath: Profile)
G53 G0 Z0
G0 X0 Y0
G0 Z25
G0 Z5
G1 Z-1 F300
G1 X10 F1200
G1 Y10
G1 X0 Z-2
G17 G3 X0.001 Y9.913 I5 J0.014
G2 X5.001 Y14.913 I5 J0
G3 X15 Y14.825 I5 J0
G2 X24.999 Y14.738 I5 J0
G3 X34.999 Y14.695 I5 J0
G3 X25 Y14.825 I-5 J0.043
G2 X25 Y14.825 I5 J0
G18 G2 X28 Z-5 I3 K0
G19 G3 Y17.825 Z-8 J3 K0
G17 G3 X28.01 Y17.815 I0.01 J0
G2 X28.086 Y35.269 I2000 J0.019
G2 X28.086 Y35.269 Z-9 I4 J0
G2 X28.086 Y35.269 Z-10 I4 J0
G1 X12.001 Y3 Z-4
G1 X0
G1 X1.234 Y2.675
G1 X1.235 Y-0.001
G0 Z5
G0 X30 Y0
G1 Z-1 F300
G41 D1
G1 X40 Y0 Z-1 F1200
G1 Y10
G1 X30
G1 Y0
G0 Z5
G40
G0 X30 Y0 Z5
M9
M5
M30
