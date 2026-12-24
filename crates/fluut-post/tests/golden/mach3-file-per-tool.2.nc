(FluutCAM 0.2.0-beta.2)
(Project: Reference suite)
(Post: fluut/mach3)
(Layers: fluut/gcode@1.12, fluut/mach3@1.0)
(Post hash: sha256:163d4332b664aa3547aaa42bb36f2e0ea21f2338a50eb91808ea0a1e10be3179)
(Tool 2 of 3: T2 5 mm drill)
(Follows T1: 6 mm flat)
(File 2 of 3)
(Moves in machine coordinates: home the machine before you run this)
G21
G17 G40 G49 G80 G90 G94
G91.1
(Dwells in seconds: G04 Dwell param in Milliseconds must be off)
(Setup: Top)
G54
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
M30
