//! Which graphics APIs the window may draw with. iced asks wgpu for every backend, and on
//! Linux that also starts OpenGL: libEGL, Mesa's drivers with LLVM and the GPU's OpenGL
//! libraries load, about 27 MB and 25 ms more, even though Vulkan is the one picked. With a
//! GPU that speaks Vulkan, Encore asks for Vulkan alone. Without one (an old GPU, a virtual
//! machine) all backends stay, so OpenGL still works there.

/// The variable wgpu (and through it iced) reads its backends from.
#[cfg(target_os = "linux")]
const BACKEND_VARIABLE: &str = "WGPU_BACKEND";

/// Limits the window to Vulkan when a GPU speaks it, unless the backend was chosen already.
/// Called first thing in `main`, before Encore starts any thread.
#[cfg(target_os = "linux")]
pub fn prefer_vulkan() {
    if std::env::var_os(BACKEND_VARIABLE).is_some() {
        return;
    }
    // The variable is set before looking for the GPU, while Encore has a single thread: the
    // Vulkan driver may start threads of its own. Without a GPU no driver ran, so taking the
    // variable back is still alone.
    // SAFETY: no other thread exists yet that could read the environment at the same time.
    unsafe { std::env::set_var(BACKEND_VARIABLE, "vulkan") };
    if !has_vulkan_gpu() {
        // SAFETY: as above; without a Vulkan GPU no driver started a thread.
        unsafe { std::env::remove_var(BACKEND_VARIABLE) };
    }
}

#[cfg(not(target_os = "linux"))]
pub fn prefer_vulkan() {}

/// Whether a GPU (not a software renderer like lavapipe) answers through Vulkan.
#[cfg(target_os = "linux")]
fn has_vulkan_gpu() -> bool {
    use iced::wgpu::{Backends, DeviceType, Instance, InstanceDescriptor};

    let instance = Instance::new(&InstanceDescriptor {
        backends: Backends::VULKAN,
        ..Default::default()
    });
    instance
        .enumerate_adapters(Backends::VULKAN)
        .iter()
        .any(|adapter| adapter.get_info().device_type != DeviceType::Cpu)
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;

    /// On a machine with a Vulkan GPU it is found: `cargo test -- --ignored finds_the_vulkan_gpu`.
    #[test]
    #[ignore = "needs a GPU with Vulkan"]
    fn finds_the_vulkan_gpu() {
        let started = std::time::Instant::now();
        assert!(has_vulkan_gpu());
        assert!(
            started.elapsed().as_millis() < 500,
            "{:?}",
            started.elapsed()
        );
    }
}
