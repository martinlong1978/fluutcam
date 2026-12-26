// SPDX-License-Identifier: MIT OR Apache-2.0

//! What a drawing says of its curves besides where they are (#137): layers,
//! groups, names, colours, what is hidden, fill and line, and its texts.

use fluut_io_2d::{Import2D, Limits, Options, read_dxf, read_svg};
use fluut_topo::CurveLook;

fn svg(body: &str) -> Import2D {
    let s = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" \
         xmlns:inkscape=\"http://www.inkscape.org/namespaces/inkscape\" \
         width=\"100mm\" height=\"100mm\" viewBox=\"0 0 100 100\">{body}</svg>"
    );
    read_svg(s.as_bytes(), &Options::default()).unwrap()
}

/// `body` is group codes and values, one after the other on lines.
fn dxf(tables: &str, blocks: &str, entities: &str) -> Import2D {
    let section = |name: &str, text: &str| format!("0\nSECTION\n2\n{name}\n{text}0\nENDSEC\n");
    let s = section("TABLES", tables)
        + &section("BLOCKS", blocks)
        + &section("ENTITIES", entities)
        + "0\nEOF\n";
    let opts = Options {
        scale: Some(1.0),
        ..Options::default()
    };
    read_dxf(s.as_bytes(), &opts).unwrap()
}

/// Every look, body by body.
fn looks(r: &Import2D) -> Vec<CurveLook> {
    for w in &r.wires {
        assert_eq!(w.looks.len(), w.curves.len(), "{}", w.name);
    }
    let all = r.wires.iter().flat_map(|w| &w.looks);
    all.map(|l| (**l).clone()).collect()
}

/// Which curves are hidden, `x` for each.
fn hidden(r: &Import2D) -> String {
    let all = looks(r).into_iter();
    all.map(|l| if l.hidden { 'x' } else { '.' }).collect()
}

const LINE: &str = "<path d=\"M0 0H5\" stroke=\"red\"/>";

#[test]
fn an_svg_keeps_layers_groups_names_and_colours() {
    let r = svg(
        "<g inkscape:groupmode=\"layer\" inkscape:label=\"Cut out\" id=\"layer1\">\
           <g id=\"leaf\"><g inkscape:label=\"tip\">\
             <circle id=\"c7\" r=\"3\" style=\"fill:none;stroke:#0a0;stroke-width:0.5\"/>\
           </g></g>\
           <rect id=\"r1\" inkscape:label=\"Frame\" width=\"4\" height=\"3\" fill=\"navy\"/>\
         </g>\
         <g id=\"no_layer\"><circle r=\"1\"/></g>",
    );
    let l = looks(&r);
    assert_eq!(l.len(), 6);
    assert_eq!(
        l[0],
        CurveLook {
            layer: Some("Cut out".into()),
            group: Some("leaf/tip".into()),
            name: Some("c7".into()),
            color: Some("#00aa00".into()),
            hidden: false,
            fill: false,
            stroke: Some(0.5),
        }
    );
    // The four sides of the rectangle are one shape.
    for x in &l[1..5] {
        assert_eq!(x.name.as_deref(), Some("Frame"));
        assert_eq!(x.group, None);
        assert_eq!((x.fill, x.stroke), (true, None));
        assert_eq!(x.color.as_deref(), Some("#000080"));
    }
    // Where layers have a mark, a group without one is none.
    assert_eq!(
        (&l[5].layer, l[5].group.as_deref()),
        (&None, Some("no_layer"))
    );
    assert_eq!(l[5].color.as_deref(), Some("#000000"));
    let other = svg("<g id=\"Layer_x5F_2_xZZ_\"><g id=\"in\"><circle r=\"1\"/></g></g>");
    let l = looks(&other);
    assert_eq!(l[0].layer.as_deref(), Some("Layer_2_xZZ_"));
    assert_eq!(l[0].group.as_deref(), Some("in"));
    assert_eq!(r.report.hidden, 0);
    assert_eq!(r.report.stroked, 1);
}

#[test]
fn an_svg_hides_what_it_does_not_draw() {
    for (body, want) in [
        (format!("{LINE}<g display=\"none\">{LINE}</g>"), ".x"),
        (
            format!("<g style=\"display:none\"><g display=\"inline\">{LINE}</g></g>"),
            "x",
        ),
        // A part of a group that is not visible can be visible; a part of one
        // that is not displayed cannot.
        (
            format!("<g visibility=\"hidden\">{LINE}<g visibility=\"visible\">{LINE}</g></g>"),
            "x.",
        ),
        (format!("<g opacity=\"0\">{LINE}</g>{LINE}"), "x."),
        ("<path d=\"M0 0H5\" fill=\"none\"/>".into(), "x"),
        (
            "<path d=\"M0 0H5\" fill=\"none\" stroke=\"red\" stroke-width=\"0\"/>".into(),
            "x",
        ),
        (
            "<path d=\"M0 0H5\" fill=\"none\" stroke=\"red\" stroke-opacity=\"0\"/>".into(),
            "x",
        ),
        ("<path d=\"M0 0H5\" fill=\"transparent\"/>".into(), "x"),
        ("<path d=\"M0 0H5\" fill=\"url(#g)\"/>".into(), "."),
        // `use` takes the look of the place where it is.
        (
            "<defs><path id=\"p\" d=\"M0 0H5\"/></defs><use href=\"#p\"/>\
             <use href=\"#p\" display=\"none\"/><g fill=\"none\"><use href=\"#p\"/></g>"
                .into(),
            ".xx",
        ),
    ] {
        let r = svg(&body);
        assert_eq!(hidden(&r), want, "{body}");
        assert_eq!(
            r.report.hidden as usize,
            want.matches('x').count(),
            "{body}"
        );
    }
}

#[test]
fn a_style_sheet_counts_as_the_browser_has_it() {
    let sheet = "<style>/* a */ .off, .gone { display: none } path { fill: none }\n\
                 .line { stroke: #123456 } #one { stroke: blue !important }\n\
                 path.line { stroke-width: 2px } @media print { .line { display: none } }\n\
                 @charset \"x\"; g > .line { display: none }</style>";
    let r = svg(&format!(
        "{sheet}<path class=\"line\" d=\"M0 0H5\"/>\
         <path class=\"line off\" d=\"M0 1H5\"/>\
         <path id=\"one\" class=\"line\" style=\"stroke:red\" d=\"M0 2H5\"/>\
         <path class=\"line\" style=\"stroke:none\" d=\"M0 3H5\"/>\
         <path class=\"line\" stroke=\"red\" d=\"M0 4H5\"/>"
    ));
    assert_eq!(hidden(&r), ".x.x.");
    let l = looks(&r);
    let colour = |i: usize| l[i].color.as_deref().unwrap();
    assert_eq!(colour(0), "#123456");
    assert_eq!(l[0].stroke, Some(2.0));
    assert_eq!(colour(2), "#0000ff");
    // An attribute gives way to any rule.
    assert_eq!(colour(4), "#123456");
    // What was not understood could have hidden something: it is said.
    let w = r.report.warnings.join("\n");
    assert!(w.contains("g > .line"), "{w}");
    assert!(w.contains("@media"), "{w}");
}

#[test]
fn an_svg_names_its_texts() {
    let r = svg(&format!(
        "{LINE}<text>Hello <tspan>big</tspan>\n world</text><text display=\"none\">no</text>\
         <g><text>Two</text></g>"
    ));
    assert_eq!(r.report.texts, ["Hello big world", "Two"]);
    assert_eq!(r.report.text_count, 2);
    assert_eq!(r.report.ignored.len(), 0);
}

const LAYERS: &str = "0\nTABLE\n2\nLAYER\n70\n5\n\
    0\nLAYER\n2\nOpen\n70\n0\n62\n3\n\
    0\nLAYER\n2\nOff\n70\n0\n62\n-5\n\
    0\nLAYER\n2\nFrozen\n70\n1\n62\n1\n\
    0\nLAYER\n2\nTrue\n70\n0\n62\n7\n420\n1193046\n\
    0\nENDTAB\n";

fn dxf_line(layer: &str, more: &str) -> String {
    format!("0\nLINE\n8\n{layer}\n{more}10\n0\n20\n0\n11\n5\n21\n0\n")
}

#[test]
fn a_dxf_keeps_layers_blocks_and_colours() {
    let block = format!(
        "0\nBLOCK\n2\nHinge\n10\n0\n20\n0\n{}{}0\nENDBLK\n",
        dxf_line("0", "62\n0\n"),
        dxf_line("True", "")
    );
    let r = dxf(
        LAYERS,
        &block,
        &(dxf_line("Open", "")
            + &dxf_line("open", "62\n1\n")
            + "0\nINSERT\n2\nHINGE\n8\nOpen\n62\n5\n10\n0\n20\n9\n"),
    );
    let by = |layer: &str| -> Vec<CurveLook> {
        let w = r.wires.iter().find(|w| w.name == layer).unwrap();
        w.looks.iter().map(|l| (**l).clone()).collect()
    };
    let open = by("Open");
    assert_eq!(open[0].color.as_deref(), Some("#00ff00"));
    assert_eq!(open[0].layer.as_deref(), Some("Open"));
    assert_eq!(open[0].group, None);
    assert_eq!((open[0].fill, open[0].stroke), (false, Some(0.0)));
    // In a block, layer 0 and "by block" are those of the insert.
    assert_eq!(open[1].color.as_deref(), Some("#0000ff"));
    assert_eq!(open[1].group.as_deref(), Some("HINGE"));
    let own = by("True");
    assert_eq!(own[0].color.as_deref(), Some("#123456"));
    assert_eq!(own[0].group.as_deref(), Some("HINGE"));
    assert_eq!(by("open")[0].color.as_deref(), Some("#ff0000"));
    assert_eq!((r.report.hidden, r.report.stroked), (0, 0));
}

#[test]
fn a_dxf_hides_what_is_off_frozen_or_invisible() {
    let block = format!(
        "0\nBLOCK\n2\nB\n10\n0\n20\n0\n{}{}0\nENDBLK\n",
        dxf_line("0", ""),
        dxf_line("Open", "")
    );
    let insert =
        |layer: &str, more: &str| format!("0\nINSERT\n2\nB\n8\n{layer}\n{more}10\n0\n20\n9\n");
    for (entities, want) in [
        (dxf_line("Open", "") + &dxf_line("Open", "60\n1\n"), ".x"),
        (dxf_line("Off", ""), "x"),
        (dxf_line("OFF", ""), "x"),
        (dxf_line("Frozen", ""), "x"),
        (dxf_line("Nowhere", ""), "."),
        // A layer that is off hides what is on it; one that is frozen hides
        // the whole block.
        (insert("Off", ""), "x."),
        (insert("Frozen", ""), "xx"),
        (insert("Open", "60\n1\n"), "xx"),
    ] {
        let r = dxf(LAYERS, &block, &entities);
        assert_eq!(hidden(&r), want, "{entities}");
        assert_eq!(r.report.hidden as usize, want.matches('x').count());
    }
}

#[test]
fn a_dxf_names_its_texts_and_the_lines_with_a_width() {
    let wide =
        |codes: &str| format!("0\nLWPOLYLINE\n8\nOpen\n90\n2\n{codes}10\n0\n20\n0\n10\n5\n20\n0\n");
    let r = dxf(
        LAYERS,
        "",
        &(wide("43\n2.5\n")
            + &wide("43\n0\n")
            + &wide("40\n0\n41\n1\n")
            + "0\nPOLYLINE\n8\nOpen\n40\n3\n0\nVERTEX\n10\n0\n20\n0\n0\nVERTEX\n10\n1\n20\n0\n0\nSEQEND\n"
            + "0\nTEXT\n8\nOpen\n1\nPart A\n"
            + "0\nMTEXT\n8\nOpen\n3\n{\\fArial|b0;Two \n1\nlines\\Pof \\H2x;text}\n"
            + "0\nTEXT\n8\nOff\n1\nnot shown\n"),
    );
    let w: Vec<_> = looks(&r).iter().map(|l| l.stroke).collect();
    assert_eq!(w, [Some(2.5), Some(0.0), Some(1.0), Some(3.0)]);
    assert_eq!(r.report.stroked, 3);
    assert_eq!(r.report.texts, ["Part A", "Two lines of text"]);
    assert_eq!(r.report.text_count, 2);
}

/// A small file must not make a large or a slow import.
#[test]
fn names_and_rules_have_bounds() {
    let long = "n".repeat(100_000);
    let r = svg(&format!(
        "<g id=\"{long}\"><g id=\"{long}\">{LINE}{LINE}</g></g>"
    ));
    for l in looks(&r) {
        assert!(l.layer.unwrap().len() < 300 && l.group.unwrap().len() < 300);
    }
    let rules = ".a{fill:none}".repeat(2000);
    let shapes = "<path class=\"a\" d=\"M0 0H5\"/>".repeat(2000);
    let text =
        format!("<svg xmlns=\"http://www.w3.org/2000/svg\"><style>{rules}</style>{shapes}</svg>");
    let opts = Options {
        limits: Limits {
            max_items: 100_000,
            ..Limits::default()
        },
        ..Options::default()
    };
    let e = read_svg(text.as_bytes(), &opts).unwrap_err();
    assert!(e.msg.contains("style"), "{e}");
    let texts = "<text>x</text>".repeat(500);
    let r = svg(&texts);
    assert_eq!(r.report.text_count, 500);
    assert!(r.report.texts.len() <= 100);
}
