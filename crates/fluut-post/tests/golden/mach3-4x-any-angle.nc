(FluutCAM 0.2.0-beta.2)
(Project: Reference suite)
(Post: test/own)
(Layers: fluut/gcode@1.12, fluut/mach3@1.0, fluut/mixin/rotary-a@1.2, fluut/mach3-4x@1.0, test/own@1.0)
(Post hash: sha256:afb8a29ee34308f972027f4710b8e11d431de98706f771c3ff472f4e1cf81fa7)
(Moves in machine coordinates: home the machine before you run this)
G21
G17 G40 G49 G80 G90 G94
G91.1
(Dwells in seconds: G04 Dwell param in Milliseconds must be off)
(Rotary A: Rot 360 rollover and Ang Short Rot on G0 must be off)
(Rotary A: it must be ticked under Angular properties)
(Setup: Top)
G54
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
G0 Z5
G40
G0 X30 Y0 Z5
M9
M5
(Tool: 5 mm drill)
T2 M6
M0 (Check T2 is in and measured, else reset)
G43 H2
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
G99 G82 Z-6 R2 P0.5
G80
G0 X110 Y0 Z2
G99 G85 Z-6 R2
G80
G0 X120 Y0 Z2
G99 G86 Z-6 R2 P0
G80
G0 X120 Y0 Z25
M9
M5
(Tool: 6 mm flat)
T1 M6
M0 (Check T1 is in and measured, else reset)
G43 H1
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
G53 G0 Z0
(Setup: Side)
G55
G0 A90
S20000 M3
(Toolpath: Side pocket)
G0 X0 Y0
G0 Z25
G0 X5 Y5 Z2
G1 Z-1 F400
G1 X15 F1500
G1 Y10
G0 Z25
G53 G0 Z0
(Setup: Wrap)
G56
M9
(Toolpath: Wrap)
G0 X0 Y0 A0
G0 Z30
G0 Z15
G1 Z10 F300
G93
G1 A90 F63.7
G1 A180 F63.7
G1 A270 F63.7
G1 A360 F63.7
G1 X10 A450 F53.7
G1 X20 A540 F53.7
G94
G0 Z30
M5
M30
