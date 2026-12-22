;FluutCAM 0.2.0-beta.2
;Project: Reference suite
;Post: fluut/marlin
;Layers: fluut/gcode@1.10, fluut/marlin@1.0
;Post hash: sha256:3233da95f18f19259d4a338d42f45330785988756cac25308b50e7cd58ca6a39
;Tool 3 of 3: T1 6 mm flat
;Follows T2: 5 mm drill
G21
G90
;Setup: Top
M0 Start the spindle: 20000 rpm
;Toolpath: Finish
G0 X0 Y0 Z25 F1500
;Note: Check clamps
M0
G0 X0 Y20 Z5 F1500
G1 Z-0.5 F400
G1 X20 F1500
G4 P2000
G0 X20 Y20 Z25 F1500
M0
M0 Stop the spindle
M400
