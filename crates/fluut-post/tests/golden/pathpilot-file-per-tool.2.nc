(FluutCAM 0.2.0-beta.4)
(Project: Reference suite)
(Post: fluut/pathpilot)
(Layers: fluut/gcode@1.12, fluut/linuxcnc@1.7, fluut/pathpilot@1.1)
(Post hash: sha256:9978729ba2493ec902bdc46da1127ddac03514aeec91ae1dcea43d247a2674a8)
(Tool 2 of 3: T2 5 mm drill)
(Follows T1: 6 mm flat)
(File 2 of 3)
(Moves in machine coordinates: home the machine before you run this)
G21
G17 G40 G49 G80 G90 G91.1 G94 G97
G64 P0.000394
(Top)
G54
S2500 M3
M8
(Holes)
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
G1 Z-6
G1 Z2
G0 Z25
M9
M5
M30
