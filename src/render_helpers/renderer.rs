use smithay::backend::allocator::dmabuf::Dmabuf;
use smithay::backend::renderer::vulkan::{VulkanError, VulkanFrame, VulkanRenderer, VulkanTexture};
use smithay::backend::renderer::{
    Bind, ExportMem, ImportAll, ImportMem, Offscreen, Renderer, Texture,
};

/// Trait with our main renderer requirements to save on the typing.
pub trait NiriRenderer:
    ImportAll
    + ImportMem
    + ExportMem
    + Bind<Dmabuf>
    + Offscreen<VulkanTexture>
    + Renderer<TextureId = Self::NiriTextureId, Error = Self::NiriError>
    + AsVulkanRenderer
{
    // Associated types to work around the instability of associated type bounds.
    type NiriTextureId: Texture + Clone + Send + 'static;
    type NiriError: std::error::Error + Send + Sync + From<VulkanError> + 'static;
}

impl NiriRenderer for VulkanRenderer {
    type NiriTextureId = VulkanTexture;
    type NiriError = VulkanError;
}

/// Trait for getting the underlying `VulkanRenderer`.
pub trait AsVulkanRenderer {
    fn as_vulkan_renderer(&mut self) -> &mut VulkanRenderer;
}

impl AsVulkanRenderer for VulkanRenderer {
    fn as_vulkan_renderer(&mut self) -> &mut VulkanRenderer {
        self
    }
}

/// Trait for getting the underlying `VulkanFrame`.
pub trait AsVulkanFrame<'frame, 'buffer>
where
    Self: 'frame,
{
    fn as_vulkan_frame(&mut self) -> &mut VulkanFrame<'frame, 'buffer>;
}

impl<'frame, 'buffer> AsVulkanFrame<'frame, 'buffer> for VulkanFrame<'frame, 'buffer> {
    fn as_vulkan_frame(&mut self) -> &mut VulkanFrame<'frame, 'buffer> {
        self
    }
}
