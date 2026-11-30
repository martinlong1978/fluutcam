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
        assert!(!c.declared_by().is_empty(), "{c}");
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
