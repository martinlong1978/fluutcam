// SPDX-License-Identifier: MIT OR Apache-2.0

use super::*;

#[test]
fn every_drop_warns_and_every_refusal_does_not() {
    for c in Capability::ALL {
        match c.fallback() {
            Fallback::Drop => assert!(c.warning().is_some(), "{c}"),
            Fallback::Refuse => assert!(c.warning().is_none(), "{c}"),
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
            .filter(|c| c.warning() == Some(k))
            .count();
        let want = usize::from(k != WarningKind::PostDefinition);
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
    assert_eq!(w[0].summary, "post definition: 1 warning");
    assert_eq!(w[0].details, ["unknown key `x`"]);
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
    assert!(Capability::ProgramForm.warning().is_none());
}

#[test]
fn tool_length_is_refused_without_a_warning() {
    let c = Capability::ToolLength;
    assert_eq!(c.fallback(), Fallback::Refuse);
    assert!(c.warning().is_none());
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
        Capability::MachineMoves.warning(),
        Some(WarningKind::RetractsInWorkCoordinates)
    );
    // Without a park, the tool stops where it is.
    assert_eq!(Capability::Park.fallback(), Fallback::Drop);
    assert_eq!(Capability::Park.warning(), Some(WarningKind::ParksDropped));
    // Without G38.2 a touch plate re-probe is the stop that asks for Z.
    assert_eq!(Capability::Probe.fallback(), Fallback::Emulate);
    assert_eq!(
        Capability::Probe.warning(),
        Some(WarningKind::ProbesAsPrompts)
    );
    assert!(Capability::Probe.declared_by().contains(&"probe.g38_2"));
    assert!(
        Capability::ToolLength
            .declared_by()
            .contains(&"tool_length.touch_off_g43")
    );
}
