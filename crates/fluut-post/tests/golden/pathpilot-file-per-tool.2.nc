(FluutCAM 0.2.0-beta.2)
(Project: Reference suite)
(Post: fluut/pathpilot)
(Layers: fluut/gcode@1.10, fluut/linuxcnc@1.7, fluut/pathpilot@1.0)
(Post hash: sha256:bbce4a8b15ca5f363626ebd5547911fe9d5658c84a2933dff22393c488878eba)
(Tool 2 of 3: T2 5 mm drill)
(Follows T1: 6 mm flat)
G21
G17 G40 G49 G80 G90 G91.1 G94 G97
G64 P0.000394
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
G1 Z-6
G1 Z2
G0 Z25
M9
M5
M30
