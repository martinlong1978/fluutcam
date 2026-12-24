;FluutCAM 0.2.0-beta.2
;Project: Reference suite
;Post: fluut/centroid
;Layers: fluut/gcode@1.12, fluut/centroid@1.0
;Post hash:
;sha256:105b8acb07855f8afdc9a84c79cec96402bd26a81132f61e4276fd2fe4d18239
;Tool 3 of 3: T1 6 mm flat
;Follows T2: 5 mm drill
;File 3 of 3
G21
G17 G40 G49 G80 G90 G94
:Arc centres from the start: Parameter 2 bit 0 must be off
;Setup: Top
G54
S20000 M3
M7
;Toolpath: Finish
G0 Z25
G0 X0 Y0
:Note: Check clamps
M1
S20000 M3
G0 Z25
G0 X0 Y0
G0 Y20 Z5
G1 Z-0.5 F400
G1 X20 F1500
G4 P2
G0 X20 Y20 Z25
M0
M9
M5
