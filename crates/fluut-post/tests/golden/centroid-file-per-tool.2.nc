;FluutCAM 0.2.0-beta.2
;Project: Reference suite
;Post: fluut/centroid
;Layers: fluut/gcode@1.11, fluut/centroid@1.0
;Post hash:
;sha256:f0faea9effd4f8660cae0442187684ede15464cd4334b5ac2e445c8eefa74f2e
;Tool 2 of 3: T2 5 mm drill
;Follows T1: 6 mm flat
G21
G17 G40 G49 G80 G90 G94
:Arc centres from the start: Parameter 2 bit 0 must be off
;Setup: Top
G54
S2500 M3
M8
;Toolpath: Holes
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
G99 G82 X100 Y0 Z-6 R2 P0.5
G80
G0 X110 Y0 Z2
G99 G85 X110 Y0 Z-6 R2
G80
G0 X120 Y0 Z2
G99 G85 X120 Y0 Z-6 R2
G80
G0 X120 Y0 Z25
M9
M5
