// A star for a lid, and the plug that fits in it.
let p = fluut.project;
let lid = p.add_setup(#{
    name: "Lid", kind: "sheet", material: "MDF",
    sheet: #{ width: 120, length: 100, thickness: 9 },
});
let contrast = p.add_setup(#{
    name: "Contrast", kind: "sheet", material: "MDF",
    sheet: #{ width: 100, length: 100, thickness: 9 },
});
let star = p.add_artwork(#{ name: "Star", kind: "star", points: 5, diameter: 60, inner: 30 });
// The pocket is where the artwork lies on its sheet. The plug has a place of
// its own.
lid.place(star, #{ anchor: "centre", at: [0, 0] });
let inlay = p.add_inlay(#{
    name: "Star", artwork: star, tool: "fluut/starter#vbit-60",
    pocket_depth: 5, glue_gap: 0.5, surface_gap: 1, border: 10,
    clear_tools: ["fluut/starter#flat-6"],
    pocket: lid,
    plug: #{ setup: contrast.id, anchor: "centre", at: [0, 0] },
});
let report = inlay.calculate();
print(`${inlay.name}: ${report.state}`);
for d in report.diagnostics { print(d.message); }
// A program for each sheet.
p.post(lid, "lid.ngc", #{ post: "fluut/linuxcnc" });
p.post(contrast, "contrast.ngc", #{ post: "fluut/linuxcnc" });
p.save();
