(FluutCAM 0.2.0-beta.2)
(Project: Reference suite)
(Post: fluut/gcode)
(Layers: fluut/gcode@1.7)
(Post hash: sha256:d08f953ce720be2b533a8eb52afb8cca08cc0dec6f541b6c0d6dfde4894496ec)
(Tool 2 of 3: T2 5 mm drill)
(Follows T1: 6 mm flat)
G21
G17 G40 G49 G80 G90 G94
(Top)
G54
S2500 M3
M8
(Holes)
G0 X50 Y0 Z25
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
G99 G86 Z-6 R2
G80
G0 X120 Y0 Z25
M9
M5
M30
