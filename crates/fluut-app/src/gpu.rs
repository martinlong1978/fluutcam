// SPDX-License-Identifier: MIT OR Apache-2.0

//! The graphics backends the window may start on.
//!
//! On Windows the window uses DX12, with OpenGL as the fallback, and never
//! Vulkan by default: some Intel Vulkan drivers (`igvk64.dll`, for example
//! 31.0.101.2130 on Iris Plus) crash the process while wgpu lists the
//! adapters, before the window or a crash report exists. Elsewhere the
//! choice is eframe's default, the primary backends and OpenGL.
//! `WGPU_BACKEND` (`dx12`, `vulkan`, `gl`, `metal`, or a comma list) still
//! overrides the choice on every platform.

use wgpu::Backends;

/// The backends for this platform, or the ones `WGPU_BACKEND` names.
pub fn backends() -> Backends {
    choose(Backends::from_env(), cfg!(windows))
}

/// `from_env` wins when given; otherwise the default for the platform.
pub fn choose(from_env: Option<Backends>, windows: bool) -> Backends {
    match from_env {
        Some(b) if !b.is_empty() => b,
        _ if windows => Backends::DX12 | Backends::GL,
        _ => Backends::PRIMARY | Backends::GL,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_never_starts_on_vulkan_by_default() {
        let b = choose(None, true);
        assert!(b.contains(Backends::DX12));
        assert!(b.contains(Backends::GL));
        assert!(!b.contains(Backends::VULKAN));
    }

    #[test]
    fn other_platforms_keep_the_primary_backends() {
        let b = choose(None, false);
        assert!(b.contains(Backends::VULKAN));
        assert!(b.contains(Backends::METAL));
        assert!(b.contains(Backends::GL));
    }

    #[test]
    fn the_environment_overrides_the_default() {
        assert_eq!(choose(Some(Backends::VULKAN), true), Backends::VULKAN);
        assert_eq!(choose(Some(Backends::GL), false), Backends::GL);
    }

    #[test]
    fn an_empty_override_falls_back_to_the_default() {
        assert_eq!(choose(Some(Backends::empty()), true), choose(None, true));
    }
}
