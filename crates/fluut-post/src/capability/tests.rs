// SPDX-License-Identifier: MIT OR Apache-2.0

use super::*;

#[test]
fn every_drop_warns_and_every_refusal_does_not() {
    for c in Capability::ALL {
        match c.fallback() {
            Fallback::Drop => assert!(!c.warnings().is_empty(), "{c}"),
            Fallback::Refuse => assert!(c.warnings().is_empty(), "{c}"),
            Fallback::Emulate => {}
        }
        // Splines alone have no key: no post can declare them (OQ-07).
        assert_eq!(c.declared_by().is_empty(), c == Capability::Splines, "{c}");
    }
}

#[test]
fn every_fallback_kind_belongs_to_one_capability() {
    for k in WarningKind::ALL {
        let owners = Capability::ALL
            .into_iter()
            .filter(|c| c.warnings().contains(&k))
            .count();
        // These are no fault of what the post can write.
        let of_none = [
            WarningKind::PostDefinition,
            WarningKind::ZeroInEachOffset,
            WarningKind::NewerOriginals,
        ];
        let want = usize::from(!of_none.contains(&k));
        assert_eq!(owners, want, "{k:?}");
    }
    assert_eq!(
        WarningKind::ArcsAsLines.capability(),
        Some(Capability::Arcs)
    );
}

#[test]
fn ids_are_unique() {
    let mut ids: Vec<&str> = Capability::ALL.iter().map(|c| c.id()).collect();
    ids.extend(WarningKind::ALL.iter().map(|k| k.id()));
    let n = ids.len();
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(ids.len(), n);
}

#[test]
fn definition_warnings_are_one_group() {
    let w = Fallbacks::default().group(&PostJob::default(), &["unknown key `x`".into()]);
    assert_eq!(w.len(), 1);
    assert_eq!(w[0].summary(), "post definition: 1 warning");
    assert_eq!(w[0].details(), ["unknown key `x`"]);
    assert!(
        Fallbacks::default()
            .group(&PostJob::default(), &[])
            .is_empty()
    );
}

#[test]
fn the_program_end_is_required_and_refused_when_unset() {
    let c = Capability::ProgramEnd;
    assert_eq!(c.fallback(), Fallback::Refuse);
    for key in c.declared_by() {
        let block = key.strip_prefix("blocks.").unwrap();
        assert!(crate::post::REQUIRED_BLOCKS.contains(&block), "{key}");
    }
    assert_eq!(Capability::ProgramForm.fallback(), Fallback::Emulate);
    assert!(Capability::ProgramForm.warnings().is_empty());
}

#[test]
fn tool_length_is_refused_without_a_warning() {
    let c = Capability::ToolLength;
    assert_eq!(c.fallback(), Fallback::Refuse);
    assert!(c.warnings().is_empty());
    assert!(c.declared_by().contains(&"tool_length.method"));
}

#[test]
fn tool_change_park_and_machine_moves_follow_d18() {
    // A style the post cannot write is refused (#80).
    assert_eq!(Capability::ToolChange.fallback(), Fallback::Refuse);
    assert!(
        Capability::ToolChange
            .declared_by()
            .contains(&"tool_change.styles")
    );
    // Without G53 the retract goes to the safe Z in work coordinates.
    assert_eq!(Capability::MachineMoves.fallback(), Fallback::Emulate);
    assert_eq!(
        Capability::MachineMoves.warnings(),
        [
            WarningKind::MachineCoordinates,
            WarningKind::TurnsBeforeRise,
            WarningKind::RetractsInWorkCoordinates
        ]
    );
    // Without a park, the tool stops where it is.
    assert_eq!(Capability::Park.fallback(), Fallback::Drop);
    assert_eq!(Capability::Park.warnings(), [WarningKind::ParksDropped]);
    // Without G38.2 a touch plate re-probe is the stop that asks for Z.
    assert_eq!(Capability::Probe.fallback(), Fallback::Emulate);
    assert_eq!(Capability::Probe.warnings(), [WarningKind::ProbesAsPrompts]);
    assert!(Capability::Probe.declared_by().contains(&"probe.g38_2"));
    assert!(
        Capability::ToolLength
            .declared_by()
            .contains(&"tool_length.touch_off_g43")
    );
}

/// Every warning kind has its label and its counts in the text catalogue
/// (#83), so no warning text bypasses it.
#[test]
fn every_warning_kind_is_in_the_catalogue() {
    let c = fluut_i18n::shared_english();
    for k in WarningKind::ALL {
        for id in [
            format!("post-warning-{}", k.id()),
            format!("post-warning-{}-one", k.id()),
            format!("post-warning-{}-many", k.id()),
        ] {
            assert!(c.has(&id), "{id}");
        }
    }
    for id in [
        "post-warning-summary",
        "post-warning-summary-one-toolpath",
        "post-warning-summary-toolpaths",
        "post-warning-at-toolpath",
        "post-warning-at-program",
    ] {
        assert!(c.has(id), "{id}");
    }
}

/// Every reason the emitter gives is a catalogue message.
#[test]
fn every_reason_the_emitter_gives_is_in_the_catalogue() {
    let c = fluut_i18n::shared_english();
    let src = include_str!("../emit.rs");
    let src = src.split("#[cfg(test)]\nmod tests;").collect::<String>();
    let mut n = 0;
    for lit in src.split('"').skip(1).step_by(2) {
        if lit.starts_with("post-reason-") || lit.starts_with("post-warning-") {
            n += 1;
            assert!(c.has(lit), "{lit}");
        }
    }
    assert!(n >= 20, "only {n} reasons found");
}

/// The summary and the details read in the user's language: in the
/// pseudo-locale every piece is the catalogue's.
#[test]
fn warnings_read_in_the_catalogue_language() {
    let mut f = Fallbacks::default();
    let job = PostJob {
        setups: vec![crate::job::SetupJob {
            name: "Top".into(),
            toolpaths: Vec::new(),
            ..Default::default()
        }],
        ..PostJob::default()
    };
    f.record(
        WarningKind::DwellsClamped,
        None,
        Reason::with("post-reason-dwell-max", "max", "327.67".into()),
    );
    f.record(
        WarningKind::DwellsClamped,
        None,
        Reason::with("post-reason-dwell-max", "max", "327.67".into()),
    );
    let w = f.group(&job, &[]);
    assert_eq!(w.len(), 1);
    assert_eq!(w[0].count, 2);
    assert_eq!(w[0].summary(), "dwells clamped: 2 dwells");
    assert_eq!(
        w[0].details(),
        [
            "In the program: 2 dwells; the controller's longest dwell is 327.67 s (dwell.max), \
          so the dwell is shorter than asked"
        ]
    );
    let p = fluut_i18n::Catalog::pseudo();
    let s = w[0].summary_in(&p);
    assert!(s.starts_with('⟦') && !s.contains("dwells clamped"), "{s}");
    let d = &w[0].details_in(&p)[0];
    assert!(d.contains("327.67") && !d.contains("longest"), "{d}");
}

/// The program text form (#84): each part is made to fit, with a warning;
/// what cannot be made to fit is refused by the dialect check.
#[test]
fn the_text_form_is_emulated_with_warnings() {
    for (c, key, kinds) in [
        (
            Capability::LineLength,
            "output.max_line_length",
            &[WarningKind::CommentsShortened, WarningKind::CommentsDropped][..],
        ),
        (
            Capability::CommentStyles,
            "comments.styles",
            &[WarningKind::CommentTextReshaped][..],
        ),
        (
            Capability::Characters,
            "output.characters",
            &[WarningKind::CharactersReplaced][..],
        ),
        (
            Capability::LineNumbers,
            "line_numbering.maximum",
            &[WarningKind::LineNumbersRestarted][..],
        ),
    ] {
        assert_eq!(c.fallback(), Fallback::Emulate, "{c}");
        assert!(c.declared_by().contains(&key), "{c}");
        assert_eq!(c.warnings(), kinds, "{c}");
    }
}
