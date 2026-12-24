(FluutCAM 0.2.0-beta.2)
(Project: Reference suite)
(Post: fluut/mach3)
(Layers: fluut/gcode@1.11, fluut/mach3@1.0)
(Post hash: sha256:b5f6f2398f66736ba1912c41f766eef5c107ab81cbc5745b4e575e0dcfebff2a)
(Moves in machine coordinates: home the machine before you run this)
G21
G17 G40 G49 G80 G90 G94
G91.1
(Dwells in seconds: G04 Dwell param in Milliseconds must be off)
(Setup: Top)
G54
(Tool: M6 tap)
T2 M6
M0 (Check T2 is in and measured, else reset)
G43 H2
S450 M3
M8
(Toolpath: Tap M6)
G53 G0 Z0
G0 X50 Y0
G0 Z25
G0 Z3
G99 G84 Z-12 R3 F450
X60
G80
G0 X60 Y0 Z10
G0 X70
G0 Z3
G99 G84 Z-12 R3 F450
G80
G0 X70 Y0 Z25
M9
M5
(Tool: 6 mm flat)
T1 M6
M0 (Check T1 is in and measured, else reset)
G43 H1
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
G40
G0 X30 Y0 Z5
M9
M5
M30
