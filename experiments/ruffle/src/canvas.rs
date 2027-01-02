//! What Ruffle draws on.

use std::{
    pin::pin,
    sync::Arc,
    task::{Context, Poll, Waker},
};

use f4_oracle::scaleform::SCREEN;
use ruffle_render_wgpu::{
    backend::WgpuRenderBackend,
    descriptors::Descriptors,
    target::TextureTarget,
    wgpu::{Backends, DeviceDescriptor, Instance, InstanceDescriptor},
};

/// What a movie can be drawn on without a window.
pub type Canvas = WgpuRenderBackend<TextureTarget>;

/// Makes a canvas as large as the screen of the tests, with the first device that Vulkan finds. It is set up as our own
/// renderer needs it, so that both can share one and movies become textures of ours.
///
/// # Errors
///
/// If there is no device that can do what both need.
pub fn canvas() -> Result<Canvas, String> {
    let instance = Instance::new(InstanceDescriptor::new_without_display_handle());
    let adapters = wait(instance.enumerate_adapters(Backends::VULKAN));
    let adapter = adapters.into_iter().next().ok_or("there is no driver for Vulkan")?;
    let needed = DeviceDescriptor {
        required_features: f4_render::NEEDED,
        required_limits: adapter.limits(),
        ..DeviceDescriptor::default()
    };
    let (device, queue) = wait(adapter.request_device(&needed)).map_err(|error| error.to_string())?;
    let target = TextureTarget::new(&device, (SCREEN[0], SCREEN[1])).map_err(|error| error.to_string())?;
    Canvas::new(Arc::new(Descriptors::new(instance, adapter, device, queue)), target).map_err(|error| error.to_string())
}

/// What `wgpu` waits for is there at once, other than in a browser.
fn wait<T>(future: impl Future<Output = T>) -> T {
    let mut future = pin!(future);
    loop {
        if let Poll::Ready(result) = future.as_mut().poll(&mut Context::from_waker(Waker::noop())) {
            return result;
        }
    }
}
