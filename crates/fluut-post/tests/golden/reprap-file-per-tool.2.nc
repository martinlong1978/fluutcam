;FluutCAM 0.2.0-beta.2
;Project: Reference suite
;Post: fluut/reprap
;Layers: fluut/gcode@1.10, fluut/reprap@1.0
;Post hash: sha256:5eeda50d65f0cb30cc449615f372c18a3e4bb3c2ceee76bb34616445a1c532a4
;Tool 2 of 3: T2 5 mm drill
;Follows T1: 6 mm flat
G21
M453
G17 G90 G94
;Setup: Top
G54
M3 P0 S2500
;Toolpath: Holes
G0 X50 Y0 Z25
G0 Z2
G1 Z-6 F150
G0 Z2
G0 X60
G1 Z-6
G0 Z2
G0 X70
G1 Z-2.5
G0 Z2
G0 Z-2
G1 Z-5
G0 Z2
G0 Z-4.5
G1 Z-6
G0 Z2
G0 X80
G1 Z-2.5
G0 Z2
G0 Z-2
G1 Z-5
G0 Z2
G0 Z-4.5
G1 Z-6
G0 Z2
G0 X90
G1 Z-2
G0 Z-1.5
G1 Z-4
G0 Z-3.5
G1 Z-6
G0 Z2
G0 X100
G1 Z-6
G4 P500
G0 Z2
G0 X110
G1 Z-6
G1 Z2
G0 X120
G1 Z-6
G1 Z2
G0 Z25
M5 P0
M5
M2
