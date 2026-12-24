;FluutCAM 0.2.0-beta.3
;Project: Reference suite
;Post: test/p
;Layers: fluut/gcode@1.12, fluut/marlin@1.0, test/p@1.0
;Post hash: sha256:cf62fdc0d432863baa2aaed27478b58fc9be100a7569d1a080bfeb5978fe3826
;Tool 3 of 3: T1 6 mm flat
;Follows T2: 5 mm drill
;File 3 of 3
G21
G90
;Setup: Top
G54
M3 S20000
M7
;Toolpath: Finish
G0 Z25 F6000
G0 X0 Y0 F6000
;Note: Check clamps
M0
M3 S20000
G0 Z25 F6000
G0 X0 Y0 F6000
G0 Y20 Z5 F6000
G1 Z-0.5 F400
G1 X20 F1500
G4 P2000
G0 X20 Y20 Z25 F6000
M0
M9
M5
M400
