// SPDX-License-Identifier: MIT OR Apache-2.0

//! The roughing stepover of a tool preset (#246).

use fluut_model::Diagnostic;
use fluut_model::params::{Num, PValue, Params, ToolpathTypeId};
use fluut_model::project::Toolpath;
use fluut_model::resolve::{preset_key, resolve};
use fluut_model::tools::{BUILTIN_TOOLS, Tool, ToolLibrary};
use fluut_model::validate::{ValidateCx, validate};

fn starter(id: &str) -> Tool {
    let (lib, w) = ToolLibrary::parse(BUILTIN_TOOLS[0].1).unwrap();
    assert!(w.is_empty(), "{w:?}");
    lib.tool(id).unwrap().clone()
}

fn tool(shape: &str, extra: &str) -> Tool {
    let radius = if shape == "bull" {
        "corner_radius = 1\n"
    } else {
        ""
    };
    let src = format!(
        "format = \"fluut.tools/1\"\nid = \"l\"\n[[tool]]\nid = \"t\"\nshape = \"{shape}\"\n\
         diameter = 6\n{radius}[[tool.preset]]\nmaterial = \"MDF\"\nrpm = 18000\nfeed = 2000\n\
         plunge = 600\nstep_down = 3\n{extra}"
    );
    ToolLibrary::parse(&src).unwrap().0.tools.remove(0)
}

const BOTH: &str = "stepover = 0.6\nstepover_rough = 1.8\n";
const FINE: &str = "stepover = 0.6\n";

fn stepover(kind: ToolpathTypeId, t: &Tool) -> Option<f64> {
    resolve(&Params::new(kind), t, Some("MDF")).stepover()
}

#[test]
fn roughing_types_take_the_roughing_stepover_and_finishing_types_the_other() {
    use ToolpathTypeId as T;
    let ball = tool("ball", BOTH);
    for kind in [T::Pocket3d, T::RotaryRough] {
        assert_eq!(stepover(kind, &ball), Some(1.8), "{kind}");
    }
    for kind in [
        T::Parallel,
        T::Horizontal,
        T::Spiral,
        T::Scallop,
        T::SteepAndShallow,
        T::RotaryAroundA,
        T::RotarySpiral,
        // A ball leaves its ridges on the floor that these finish.
        T::Pocket2d,
        T::Face,
    ] {
        assert_eq!(stepover(kind, &ball), Some(0.6), "{kind}");
    }
    // A flat floor is flat with any stepover within the flat of the tool.
    for shape in ["flat", "bull"] {
        let t = tool(shape, BOTH);
        for kind in [T::Pocket2d, T::Face, T::Pocket3d] {
            assert_eq!(stepover(kind, &t), Some(1.8), "{shape} {kind}");
        }
        assert_eq!(stepover(T::Parallel, &t), Some(0.6), "{shape}");
    }
}

#[test]
fn a_preset_without_a_roughing_stepover_behaves_as_before() {
    let ball = tool("ball", FINE);
    assert_eq!(stepover(ToolpathTypeId::Pocket3d, &ball), Some(0.6));
    assert_eq!(
        preset_key(ToolpathTypeId::Pocket3d, &ball, Some("MDF"), "stepover"),
        "stepover"
    );
    // Only a roughing stepover: finishing types have none.
    let only = tool("ball", "stepover_rough = 1.8\n");
    assert_eq!(stepover(ToolpathTypeId::Pocket3d, &only), Some(1.8));
    assert_eq!(stepover(ToolpathTypeId::Parallel, &only), None);
}

#[test]
fn a_typed_stepover_wins() {
    let ball = tool("ball", BOTH);
    let mut p = Params::new(ToolpathTypeId::Pocket3d);
    p.set("passes.stepover", Some(PValue::Num(Num::float(1.1))))
        .unwrap();
    assert_eq!(resolve(&p, &ball, Some("MDF")).stepover(), Some(1.1));
}

#[test]
fn the_starter_ball_roughs_with_its_roughing_stepover() {
    let ball = starter("ball-6");
    assert_eq!(stepover(ToolpathTypeId::Pocket3d, &ball), Some(1.8));
    assert_eq!(stepover(ToolpathTypeId::Scallop, &ball), Some(0.6));
}

const CODE: &str = "param.passes.stepover.fine_for_roughing";

fn fine(kind: ToolpathTypeId, t: &Tool, typed: Option<f64>) -> Option<Diagnostic> {
    let mut params = Params::new(kind);
    if let Some(v) = typed {
        let path = if kind == ToolpathTypeId::RotaryRough {
            "passes.stepover_x"
        } else {
            "passes.stepover"
        };
        params.set(path, Some(PValue::Num(Num::float(v)))).unwrap();
    }
    let mut tp = Toolpath::new("t", "t", kind, "l#t");
    tp.params = params;
    let cx = ValidateCx {
        material: Some("MDF"),
        ..ValidateCx::new(Some(t))
    };
    validate(&tp, &cx).into_iter().find(|d| d.code == CODE)
}

#[test]
fn a_roughing_type_says_when_it_takes_a_fine_stepover() {
    use ToolpathTypeId as T;
    let ball = tool("ball", FINE);
    let d = fine(T::Pocket3d, &ball, None).expect("a message");
    assert_eq!(d.field.as_deref(), Some("passes.stepover"));
    for part in ["0.6 mm", "10 %", "preset", "MDF", "roughing stepover"] {
        assert!(d.message.contains(part), "{part}: {}", d.message);
    }
    let d = fine(T::RotaryRough, &ball, None).expect("a message");
    assert_eq!(d.field.as_deref(), Some("passes.stepover_x"));
    for kind in [T::Pocket3d, T::Pocket2d, T::Face] {
        assert!(fine(kind, &tool("bull", FINE), None).is_some(), "{kind}");
    }
    // Typed, given a roughing value, large enough, or not roughing.
    assert!(fine(T::Pocket3d, &ball, Some(0.6)).is_none());
    assert!(fine(T::RotaryRough, &ball, Some(0.6)).is_none());
    assert!(fine(T::Pocket3d, &tool("ball", BOTH), None).is_none());
    assert!(fine(T::Pocket3d, &tool("ball", "stepover = 0.9\n"), None).is_none());
    assert!(fine(T::Pocket3d, &tool("flat", FINE), None).is_none());
    assert!(fine(T::Parallel, &ball, None).is_none());
    // A ball in a 2D pocket or face finishes the floor.
    assert!(fine(T::Pocket2d, &ball, None).is_none());
    assert!(fine(T::Face, &ball, None).is_none());
}

#[test]
fn the_tools_for_flat_areas_of_a_carving_take_the_value_of_a_2d_pocket() {
    // The list of the inspector asks with the kind of the carving.
    for (shape, key) in [("flat", "stepover_rough"), ("ball", "stepover")] {
        let t = tool(shape, BOTH);
        let got = preset_key(ToolpathTypeId::Engrave, &t, Some("MDF"), "stepover");
        assert_eq!(got, key, "{shape}");
    }
}
