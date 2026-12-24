;FluutCAM 0.2.0-beta.3
;Project: Reference suite
;Post: fluut/reprap
;Layers: fluut/gcode@1.12, fluut/reprap@1.1
;Post hash: sha256:11d7c6e8bdd44636624d9e3bd0aea01a2a734b84c4fd386d100e38a7e036f286
;Tool 3 of 3: T1 6 mm flat
;Follows T2: 5 mm drill
;File 3 of 3
G21
M453
G17 G90 G94
;Setup: Top
G54
M3 P0 S20000
;Toolpath: Finish
G0 Z25
G0 X0 Y0
;Note: Check clamps
M400
M291 P"Press OK to go on" R"Stop" S3
M3 P0 S20000
G0 Z25
G0 X0 Y0
G0 Y20 Z5
G1 Z-0.5 F400
G1 X20 F1500
G4 P2000
G0 X20 Y20 Z25
M400
M291 P"Press OK to go on" R"Stop" S3
M5 P0
M5
M2
