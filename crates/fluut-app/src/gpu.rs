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

use std::sync::{Arc, Mutex};
use wgpu::Backends;

/// What the graphics card refused (#231). Without a handler `wgpu` ends the
/// program on any error; with this one it is kept, for the viewport to show,
/// and the program goes on: the project can still be saved.
#[derive(Clone, Debug, Default)]
pub struct GpuErrors(Arc<Mutex<Option<String>>>);

impl GpuErrors {
    /// Takes the errors of `device` from now on.
    pub fn watch(&self, device: &wgpu::Device) {
        let errors = self.clone();
        device.on_uncaptured_error(Arc::new(move |e: wgpu::Error| errors.note(&e.to_string())));
        device.set_device_lost_callback(|reason, message| {
            log::warn!("the graphics device is gone ({reason:?}): {message}");
        });
    }

    /// Keeps the first error until [`Self::clear`], and logs it then only:
    /// one that comes back with every frame is logged once.
    fn note(&self, error: &str) {
        let text = error
            .lines()
            .map(str::trim)
            .filter(|l| !matches!(*l, "" | "Validation Error" | "Caused by:"))
            .collect::<Vec<_>>()
            .join(" ");
        let mut first = self
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if first.is_none() {
            log::error!("the graphics card: {text}");
            *first = Some(text);
        }
    }

    pub fn get(&self) -> Option<String> {
        self.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }

    pub fn clear(&self) {
        *self
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = None;
    }
}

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

    /// A buffer the card cannot hold is reported, not a panic (#231).
    #[test]
    fn an_error_of_the_card_is_kept_and_does_not_end_the_program() {
        let Some((device, _queue)) = crate::viewport::render::headless() else {
            eprintln!("no wgpu adapter: skipped");
            return;
        };
        let errors = GpuErrors::default();
        errors.watch(&device);
        let too_large = |label| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size: device.limits().max_buffer_size + 4,
                usage: wgpu::BufferUsages::VERTEX,
                mapped_at_creation: false,
            })
        };
        assert_eq!(errors.get(), None);
        let _a = too_large("fluut faces");
        let _b = too_large("fluut lines");
        let first = errors.get().expect("an error");
        assert!(first.contains("fluut faces"), "{first}");
        errors.clear();
        assert_eq!(errors.get(), None);
    }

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
