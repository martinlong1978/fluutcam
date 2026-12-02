// SPDX-License-Identifier: MIT OR Apache-2.0

//! Which toolpath types link over the in-process stock (D08 §8.2): their
//! results depend on the earlier stock-updating toolpaths. Every type that
//! cuts updates the stock (#47); the 2-D and roughing types also its
//! layers.

use fluut_model::params::ToolpathTypeId;

#[test]
fn finishing_types_link_over_the_stock() {
    for t in ToolpathTypeId::ALL {
        if t.follows_surface() {
            assert!(t.links_over_stock(), "{}", t.as_str());
            assert!(t.updates_stock(), "{}", t.as_str());
            assert!(!t.updates_layers(), "{}", t.as_str());
        }
    }
    // Rotary types and `manual_nc` read no planar stock.
    for t in ToolpathTypeId::ALL {
        if t.is_rotary() || t == ToolpathTypeId::ManualNc {
            assert!(!t.links_over_stock(), "{}", t.as_str());
        }
    }
    // Every type but `manual_nc` updates the stock; rotary finishing only
    // its top map.
    for t in ToolpathTypeId::ALL {
        assert_eq!(
            t.updates_stock(),
            t != ToolpathTypeId::ManualNc,
            "{}",
            t.as_str()
        );
    }
    assert!(ToolpathTypeId::RotaryRough.updates_layers());
    assert!(!ToolpathTypeId::RotaryAlongX.updates_layers());
}
