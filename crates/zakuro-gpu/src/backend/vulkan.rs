//! Vulkan presentation backend

use std::ffi::CStr;
use std::mem::ManuallyDrop;
use std::sync::Arc;
use std::time::Instant;

use ash::vk;
use raw_window_handle::{HasDisplayHandle, HasWindowHandle};
use zakuro_common::slow_frames::{self, Kind};

use super::vulkan_overlay::OverlayPainter;
#[cfg(drm_lease)]
use super::vulkan_panel::{self, SecondDisplay};
use super::{place, GpuScreen, HdrConfig, HdrOutputMode, Overlay, PresentError, Presenter, ScreenFilter, ScreenImage, ScreenLayout, ScreenOrientation, ScreenTransfer, Shown, Stereo, StereoMode, Viewport, Waited};
use crate::raster::hardware::{can_render, render_device};
use crate::SharedDevice;

const VERTEX_SPIRV: &[u8] = include_bytes!("../../shaders/present.vert.spv");
pub(super) const FRAGMENT_SPIRV: &[u8] = include_bytes!("../../shaders/present.frag.spv");
const STEREO_FRAGMENT_SPIRV: &[u8] = include_bytes!("../../shaders/present_stereo.frag.spv");

/// byte offset of the vertex shader's push constants
pub(super) const VERT_CONSTANTS_OFFSET: u32 = 0;

/// byte offset of the fragment shader's push constants
pub(super) const FRAG_CONSTANTS_OFFSET: u32 = 16;

/// the bytes of push constants the fragment shader reads
/// where the screen lies in its image, the bounds its samples stay inside, the filter,
/// output mode, source transfer and paper white nits,
/// and for 3D how the eyes show plus the right eye's place in its image
pub(super) const CONSTANTS: u32 = 48;
const STEREO_CONSTANTS: u32 = 96;

/// how many frames may be recorded b4 waiting on the oldest
pub(super) const FRAMES_IN_FLIGHT: usize = 2;

/// a whole image, as the area of it a screen takes and the bounds its samples stay inside, for the fragment shader
const WHOLE: [f32; 8] = [0.0, 0.0, 1.0, 1.0, 0.0, 0.0, 1.0, 1.0];

/// what a screen is drawn from in a frame
#[derive(Clone, Copy)]
enum Source {
    Nothing,
    /// the presenter's own image it uploads pixels to
    Own,
    /// one of the renderer's images, on the device they share
    Gpu(GpuScreen),
}

pub(super) fn fail(message: impl Into<String>) -> PresentError {
    PresentError::Backend(message.into())
}

pub(super) fn vk_fail(context: &str) -> impl Fn(vk::Result) -> PresentError + '_ {
    move |error| PresentError::Backend(format!("{context}: {error}"))
}

/// everything that belongs to one emulated screen
struct Screen {
    width: u32,
    height: u32,
    image: vk::Image,
    memory: vk::DeviceMemory,
    view: vk::ImageView,
    staging: vk::Buffer,
    staging_memory: vk::DeviceMemory,
    staging_mapping: *mut u8,
    staging_size: vk::DeviceSize,
    descriptor: vk::DescriptorSet,
    /// false till the image got transitioned out of UNDEFINED
    initialized: bool,
    /// set when new pixels were written into the staging buffer this frame
    dirty: bool,
    /// the image holds what the screen showed last, not one of the renderer's
    showing: bool,
}

pub struct VulkanPresenter {
    _entry: ash::Entry,
    instance: ash::Instance,
    surface_instance: ash::khr::surface::Instance,
    surface: vk::SurfaceKHR,

    physical_device: vk::PhysicalDevice,
    memory_properties: vk::PhysicalDeviceMemoryProperties,
    device: ash::Device,
    queue_family: u32,
    queue: vk::Queue,

    swapchain_device: ash::khr::swapchain::Device,
    swapchain: vk::SwapchainKHR,
    surface_format: vk::SurfaceFormatKHR,
    extent: vk::Extent2D,
    image_views: Vec<vk::ImageView>,
    framebuffers: Vec<vk::Framebuffer>,
    /// signaled once an image's picture is drawn, for its present to wait on, one per image and not per frame,
    /// a frame's fence says nothing about the present that waited, only getting the image again does
    render_finished: Vec<vk::Semaphore>,

    render_pass: vk::RenderPass,
    descriptor_layout: vk::DescriptorSetLayout,
    descriptor_pool: vk::DescriptorPool,
    pipeline_layout: vk::PipelineLayout,
    pipeline: vk::Pipeline,
    /// what draws the top screen's two pictures in one, for 3D in red and cyan or on alternate rows, w/ a set per frame in flight
    stereo_layout: vk::DescriptorSetLayout,
    stereo_pipeline_layout: vk::PipelineLayout,
    stereo_pipeline: vk::Pipeline,
    stereo_sets: Vec<vk::DescriptorSet>,
    sampler: vk::Sampler,
    /// a set per frame in flight and screen, pointed at the renderer's images when screens get drawn straight from them
    gpu_sets: Vec<[vk::DescriptorSet; 3]>,
    /// the device and instance, when the renderer draws on them too, they go w/ the last of the two instead of w/ this
    shared: Option<Arc<SharedDevice>>,
    /// does a present wait for the display, like FIFO does
    waits: bool,
    /// says when a picture was shown, where the device can
    present_wait: Option<ash::khr::present_wait::Device>,
    /// sets static HDR10/scRGB mastering display metadata when supported
    hdr_metadata: Option<ash::ext::hdr_metadata::Device>,
    hdr_config: HdrConfig,
    hdr_supported: bool,
    output_mode: HdrOutputMode,
    queued: Queued,
    /// the present mode the frontend asks for, None for the default
    preferred: Option<super::PresentMode>,
    /// the present mode the swapchain was last built with
    mode: Option<vk::PresentModeKHR>,
    /// what the last frame waited for
    waited: Waited,

    command_pool: vk::CommandPool,
    command_buffers: Vec<vk::CommandBuffer>,
    image_available: Vec<vk::Semaphore>,
    in_flight: Vec<vk::Fence>,
    frame: usize,

    /// the top screen, the bottom one and the top one's picture for the
    /// right eye
    screens: [Screen; 3],
    /// what's drawn over the screens, none only while being dropped
    overlay: Option<OverlayPainter>,
    window: (u32, u32),
    arrangement: ScreenLayout,
    orientation: ScreenOrientation,
    top_size: super::TopSize,
    filter: ScreenFilter,
    integer: bool,
    stereo: Stereo,
    /// set when the swapchain no longer matches the window
    stale: bool,
    /// the bottom screen on a panel of its own
    #[cfg(drm_lease)]
    second: SecondDisplay,
}

/// how long the last picture may take to be shown before the wait for it is given up. a window nobody sees may
/// never be shown one
const SHOWN_WITHIN: std::time::Duration = std::time::Duration::from_millis(100);
/// the presents that then go without the wait
const UNWAITED: u32 = 30;

/// the pictures handed to the display, by number, for the wait that keeps them from piling up
///
/// a display that shows them one by one takes as many as the swapchain holds, so with time to spare the game ran two
/// or three refreshes ahead of what was on screen, and a turn of the mouse was seen as much later. waiting for the
/// last picture to be up before the next one is begun leaves one in the queue, for a frame that takes longer
#[derive(Default)]
struct Queued {
    last: u64,
    /// the swapchain's first
    first: u64,
    /// presents left to go without waiting, after one that was not shown in time
    unwaited: u32,
}

impl Queued {
    /// a new swapchain, whose pictures the numbers before don't tell about
    fn restart(&mut self) {
        self.first = self.last + 1;
        self.unwaited = 0;
    }

    /// the number of the picture presented next
    fn next(&mut self) -> u64 {
        self.last += 1;
        self.last
    }

    /// the picture to wait for now that the last one is queued, the one before it
    fn awaited(&mut self) -> Option<u64> {
        if self.unwaited > 0 {
            self.unwaited -= 1;
            return None;
        }
        (self.last > self.first).then(|| self.last - 1)
    }
}

impl VulkanPresenter {
    pub fn new(
        window: &(impl HasDisplayHandle + HasWindowHandle),
        size: (u32, u32),
    ) -> Result<VulkanPresenter, PresentError> {
        let entry = crate::instance::entry()
            .map_err(|e| fail(format!("no Vulkan loader: {e}")))?;

        let display = window
            .display_handle()
            .map_err(|e| fail(format!("no display handle: {e}")))?;
        let window_handle = window
            .window_handle()
            .map_err(|e| fail(format!("no window handle: {e}")))?;

        // 1.3, which the renderer needs to share the device
        let application = vk::ApplicationInfo::default()
            .application_name(c"Zakuro")
            .application_version(vk::make_api_version(0, 0, 1, 0))
            .engine_name(c"Zakuro")
            .api_version(vk::API_VERSION_1_3);

        #[cfg_attr(not(drm_lease), allow(unused_mut))]
        let mut extensions = ash_window::enumerate_required_extensions(display.as_raw())
            .map_err(vk_fail("querying surface extensions"))?
            .to_vec();
        #[cfg(drm_lease)]
        let panel_extensions = vulkan_panel::instance_extensions(&entry);
        #[cfg(drm_lease)]
        extensions.extend(&panel_extensions);

        let instance = crate::instance::new(&entry, &application, &extensions)
            .map_err(vk_fail("creating the instance"))?;

        let surface_instance = ash::khr::surface::Instance::new(&entry, &instance);
        let surface = unsafe {
            ash_window::create_surface(
                &entry,
                &instance,
                display.as_raw(),
                window_handle.as_raw(),
                None,
            )
        }
        .map_err(vk_fail("creating the surface"))?;

        let (physical_device, queue_family) =
            pick_device(&instance, &surface_instance, surface)?;

        let properties = unsafe { instance.get_physical_device_properties(physical_device) };
        let name = unsafe { CStr::from_ptr(properties.device_name.as_ptr()) };

        let memory_properties =
            unsafe { instance.get_physical_device_memory_properties(physical_device) };

        // the renderer draws on this device too when it can,
        // so the screens it draws get shown from its images instead of copied out and back up again,
        // ZAKURO_COPY_SCREENS keeps the copies
        let copy = std::env::var_os("ZAKURO_COPY_SCREENS").is_some();
        let swapchain_extension = [ash::khr::swapchain::NAME.as_ptr()];
        let shared = if copy || !can_render(&instance, physical_device, queue_family) {
            None
        } else {
            render_device(&entry, &instance, physical_device, queue_family, &swapchain_extension)
                .inspect_err(|error| log::warn!("could not make a device to share with the renderer, {error}"))
                .ok()
                .map(Arc::new)
        };
        // not destroyed on the way out of a failure below, which leaves what was made from it, like everything else here does
        let shared = ManuallyDrop::new(shared);
        let (device, has_hdr_metadata) = match shared.as_deref() {
            Some(shared) => (shared.device.clone(), shared.hdr_metadata),
            None => {
                let available = unsafe { instance.enumerate_device_extension_properties(physical_device) }.unwrap_or_default();
                let has_hdr_meta = available
                    .iter()
                    .any(|e| e.extension_name_as_c_str() == Ok(ash::ext::hdr_metadata::NAME));
                let priorities = [1.0f32];
                let queue_info = [vk::DeviceQueueCreateInfo::default()
                    .queue_family_index(queue_family)
                    .queue_priorities(&priorities)];
                let mut extensions = swapchain_extension.to_vec();
                if has_hdr_meta {
                    extensions.push(ash::ext::hdr_metadata::NAME.as_ptr());
                }
                extensions.extend(crate::instance::portability_subset(&instance, physical_device).map(CStr::as_ptr));
                let device_info = vk::DeviceCreateInfo::default()
                    .queue_create_infos(&queue_info)
                    .enabled_extension_names(&extensions);
                let device = unsafe { instance.create_device(physical_device, &device_info, None) }
                    .map_err(vk_fail("creating the device"))?;
                (device, has_hdr_meta)
            }
        };
        let queue = unsafe { device.get_device_queue(queue_family, 0) };
        let sharing = if shared.is_some() { ", the renderer's device too" } else { "" };
        log::info!("Vulkan on {}{sharing}", name.to_string_lossy());

        let swapchain_device = ash::khr::swapchain::Device::new(&instance, &device);
        let present_wait = shared.as_ref().filter(|shared| shared.present_wait).map(|_| ash::khr::present_wait::Device::new(&instance, &device));
        let hdr_metadata = has_hdr_metadata.then(|| ash::ext::hdr_metadata::Device::new(&instance, &device));
        let hdr_config = HdrConfig::default();
        let (surface_format, output_mode, hdr_supported) =
            choose_format(&surface_instance, physical_device, surface, hdr_config.enabled)?;
        if hdr_supported {
            log::info!("Vulkan surface advertises HDR output support");
        }
        let render_pass = create_render_pass(&device, surface_format.format)?;

        let descriptor_layout = create_descriptor_layout(&device, 1)?;
        let (pipeline_layout, pipeline) =
            create_pipeline(&device, render_pass, descriptor_layout, FRAGMENT_SPIRV, CONSTANTS)?;
        let stereo_layout = create_descriptor_layout(&device, 2)?;
        let (stereo_pipeline_layout, stereo_pipeline) =
            create_pipeline(&device, render_pass, stereo_layout, STEREO_FRAGMENT_SPIRV, STEREO_CONSTANTS)?;
        let overlay_mode = shader_output_mode(surface_format.format, output_mode);
        let overlay = OverlayPainter::new(&device, render_pass, FRAMES_IN_FLIGHT, overlay_mode, hdr_config.ui_nits)?;

        let sampler = unsafe {
            device.create_sampler(
                &vk::SamplerCreateInfo::default()
                    // linear, the screens come drawn at up to 4x the console's res and get shrunk as often as grown
                    .mag_filter(vk::Filter::LINEAR)
                    .min_filter(vk::Filter::LINEAR)
                    .address_mode_u(vk::SamplerAddressMode::CLAMP_TO_EDGE)
                    .address_mode_v(vk::SamplerAddressMode::CLAMP_TO_EDGE)
                    .address_mode_w(vk::SamplerAddressMode::CLAMP_TO_EDGE),
                None,
            )
        }
        .map_err(vk_fail("creating the sampler"))?;

        let descriptor_pool = unsafe {
            // a screen whose size changes gets made again b4 the old one goes and gives its set back,
            // so there's room for both, then the sets for the renderer's images and the 3D sets,
            // which hold two pictures each
            let sets = 6 + 4 * FRAMES_IN_FLIGHT as u32;
            let sizes = [vk::DescriptorPoolSize::default()
                .ty(vk::DescriptorType::COMBINED_IMAGE_SAMPLER)
                .descriptor_count(6 + 5 * FRAMES_IN_FLIGHT as u32)];
            device.create_descriptor_pool(
                &vk::DescriptorPoolCreateInfo::default()
                    .flags(vk::DescriptorPoolCreateFlags::FREE_DESCRIPTOR_SET)
                    .pool_sizes(&sizes)
                    .max_sets(sets),
                None,
            )
        }
        .map_err(vk_fail("creating the descriptor pool"))?;

        let gpu_sets = unsafe {
            let layouts = [descriptor_layout; 3 * FRAMES_IN_FLIGHT];
            device.allocate_descriptor_sets(
                &vk::DescriptorSetAllocateInfo::default()
                    .descriptor_pool(descriptor_pool)
                    .set_layouts(&layouts),
            )
        }
        .map_err(vk_fail("allocating descriptor sets"))?
        .chunks(3)
        .map(|sets| [sets[0], sets[1], sets[2]])
        .collect();
        let stereo_sets = unsafe {
            let layouts = [stereo_layout; FRAMES_IN_FLIGHT];
            device.allocate_descriptor_sets(
                &vk::DescriptorSetAllocateInfo::default()
                    .descriptor_pool(descriptor_pool)
                    .set_layouts(&layouts),
            )
        }
        .map_err(vk_fail("allocating descriptor sets"))?;

        let command_pool = unsafe {
            device.create_command_pool(
                &vk::CommandPoolCreateInfo::default()
                    .queue_family_index(queue_family)
                    .flags(vk::CommandPoolCreateFlags::RESET_COMMAND_BUFFER),
                None,
            )
        }
        .map_err(vk_fail("creating the command pool"))?;

        let command_buffers = unsafe {
            device.allocate_command_buffers(
                &vk::CommandBufferAllocateInfo::default()
                    .command_pool(command_pool)
                    .level(vk::CommandBufferLevel::PRIMARY)
                    .command_buffer_count(FRAMES_IN_FLIGHT as u32),
            )
        }
        .map_err(vk_fail("allocating command buffers"))?;

        let mut image_available = Vec::with_capacity(FRAMES_IN_FLIGHT);
        let mut in_flight = Vec::with_capacity(FRAMES_IN_FLIGHT);
        for _ in 0..FRAMES_IN_FLIGHT {
            let semaphore_info = vk::SemaphoreCreateInfo::default();
            image_available.push(
                unsafe { device.create_semaphore(&semaphore_info, None) }
                    .map_err(vk_fail("creating a semaphore"))?,
            );
            in_flight.push(
                unsafe {
                    device.create_fence(
                        // signaled, so the first frame doesn't wait forever
                        &vk::FenceCreateInfo::default().flags(vk::FenceCreateFlags::SIGNALED),
                        None,
                    )
                }
                .map_err(vk_fail("creating a fence"))?,
            );
        }

        // the screens start at their native sizes, upload grows them if a title ever reports something different
        let screens = [
            Screen::new(
                &device,
                &memory_properties,
                descriptor_pool,
                descriptor_layout,
                sampler,
                400,
                240,
            )?,
            Screen::new(
                &device,
                &memory_properties,
                descriptor_pool,
                descriptor_layout,
                sampler,
                320,
                240,
            )?,
            Screen::new(
                &device,
                &memory_properties,
                descriptor_pool,
                descriptor_layout,
                sampler,
                400,
                240,
            )?,
        ];

        let mut presenter = VulkanPresenter {
            _entry: entry,
            instance,
            surface_instance,
            surface,
            physical_device,
            memory_properties,
            device,
            queue_family,
            queue,
            swapchain_device,
            swapchain: vk::SwapchainKHR::null(),
            surface_format,
            extent: vk::Extent2D {
                width: size.0,
                height: size.1,
            },
            image_views: Vec::new(),
            framebuffers: Vec::new(),
            render_finished: Vec::new(),
            render_pass,
            descriptor_layout,
            descriptor_pool,
            pipeline_layout,
            pipeline,
            stereo_layout,
            stereo_pipeline_layout,
            stereo_pipeline,
            stereo_sets,
            sampler,
            gpu_sets,
            shared: ManuallyDrop::into_inner(shared),
            waits: true,
            present_wait,
            hdr_metadata,
            hdr_config,
            hdr_supported,
            output_mode,
            queued: Queued::default(),
            preferred: None,
            mode: None,
            waited: Waited::default(),
            command_pool,
            command_buffers,
            image_available,
            in_flight,
            frame: 0,
            screens,
            overlay: Some(overlay),
            window: size,
            arrangement: ScreenLayout::default(),
            orientation: ScreenOrientation::default(),
            top_size: super::TopSize::NATIVE,
            filter: ScreenFilter::default(),
            integer: false,
            stereo: Stereo::default(),
            stale: false,
            #[cfg(drm_lease)]
            second: SecondDisplay::new(!panel_extensions.is_empty()),
        };

        presenter.build_swapchain()?;
        Ok(presenter)
    }

    fn build_swapchain(&mut self) -> Result<(), PresentError> {
        // what the surface offers changes when HDR is turned on or off for the display
        let (new_format, new_mode, supported) = choose_format(
            &self.surface_instance,
            self.physical_device,
            self.surface,
            self.hdr_config.enabled,
        )?;
        self.hdr_supported = supported;
        if new_format != self.surface_format || new_mode != self.output_mode {
            let new_render_pass = create_render_pass(&self.device, new_format.format)?;
            let (new_pipeline_layout, new_pipeline) = create_pipeline(
                &self.device,
                new_render_pass,
                self.descriptor_layout,
                FRAGMENT_SPIRV,
                CONSTANTS,
            )?;
            let (new_stereo_layout, new_stereo_pipeline) = match create_pipeline(
                &self.device,
                new_render_pass,
                self.stereo_layout,
                STEREO_FRAGMENT_SPIRV,
                STEREO_CONSTANTS,
            ) {
                Ok(made) => made,
                Err(err) => {
                    unsafe {
                        self.device.destroy_pipeline(new_pipeline, None);
                        self.device.destroy_pipeline_layout(new_pipeline_layout, None);
                        self.device.destroy_render_pass(new_render_pass, None);
                    }
                    return Err(err);
                }
            };
            let overlay_mode = shader_output_mode(new_format.format, new_mode);
            if let Some(painter) = &mut self.overlay {
                if let Err(err) = painter.rebuild_pipeline(
                    &self.device,
                    new_render_pass,
                    overlay_mode,
                    self.hdr_config.ui_nits,
                ) {
                    unsafe {
                        self.device.destroy_pipeline(new_stereo_pipeline, None);
                        self.device.destroy_pipeline_layout(new_stereo_layout, None);
                        self.device.destroy_pipeline(new_pipeline, None);
                        self.device.destroy_pipeline_layout(new_pipeline_layout, None);
                        self.device.destroy_render_pass(new_render_pass, None);
                    }
                    return Err(err);
                }
            }
            self.destroy_swapchain_resources();
            unsafe {
                self.device.destroy_pipeline(self.pipeline, None);
                self.device.destroy_pipeline_layout(self.pipeline_layout, None);
                self.device.destroy_pipeline(self.stereo_pipeline, None);
                self.device.destroy_pipeline_layout(self.stereo_pipeline_layout, None);
                self.device.destroy_render_pass(self.render_pass, None);
            }
            self.render_pass = new_render_pass;
            self.pipeline_layout = new_pipeline_layout;
            self.pipeline = new_pipeline;
            self.stereo_pipeline_layout = new_stereo_layout;
            self.stereo_pipeline = new_stereo_pipeline;
            self.surface_format = new_format;
            self.output_mode = new_mode;
            log::info!(
                "Vulkan swapchain switched to {} (format {}, color_space {})",
                new_mode.label(),
                new_format.format.as_raw(),
                new_format.color_space.as_raw(),
            );
        }

        let capabilities = unsafe {
            self.surface_instance
                .get_physical_device_surface_capabilities(self.physical_device, self.surface)
        }
        .map_err(vk_fail("querying surface capabilities"))?;

        // a current extent of u32::MAX means the surface takes its size from the swapchain, not the other way round
        // Android reports the panel's natural extent on some rotated surfaces.
        // Draw in SurfaceView coordinates and let the compositor rotate the image.
        let compositor_rotation = cfg!(target_os = "android")
            && capabilities.supported_transforms.contains(vk::SurfaceTransformFlagsKHR::IDENTITY);
        let extent = if capabilities.current_extent.width == u32::MAX || compositor_rotation {
            vk::Extent2D {
                width: self.window.0.clamp(
                    capabilities.min_image_extent.width,
                    capabilities.max_image_extent.width,
                ),
                height: self.window.1.clamp(
                    capabilities.min_image_extent.height,
                    capabilities.max_image_extent.height,
                ),
            }
        } else {
            capabilities.current_extent
        };

        if extent.width == 0 || extent.height == 0 {
            // the window's minimized, nothing to build
            self.extent = extent;
            return Ok(());
        }

        let mut image_count = capabilities.min_image_count + 1;
        if capabilities.max_image_count > 0 && image_count > capabilities.max_image_count {
            image_count = capabilities.max_image_count;
        }

        let present_modes = unsafe {
            self.surface_instance
                .get_physical_device_surface_present_modes(self.physical_device, self.surface)
        }
        .map_err(vk_fail("querying present modes"))?;
        // mailbox where there's one, the frontend keeps frames to the console's rate itself,
        // and a present that waits for the display (like FIFO on Mesa under Wayland) holds the next frame back w/
        // it
        // FIFO is always there otherwise, ZAKURO_PRESENT_MODE=fifo, mailbox or immediate picks one
        // the Presentation setting picks one otherwise, ZAKURO_PRESENT_MODE overrides it
        let preferred = match std::env::var("ZAKURO_PRESENT_MODE").as_deref() {
            Ok("fifo") => Some(super::PresentMode::Fifo),
            Ok("fifo relaxed") | Ok("relaxed") => Some(super::PresentMode::FifoRelaxed),
            Ok("immediate") => Some(super::PresentMode::Immediate),
            Ok("mailbox") => Some(super::PresentMode::Mailbox),
            _ => self.preferred,
        };
        let wanted = match preferred {
            Some(super::PresentMode::Fifo) => vec![vk::PresentModeKHR::FIFO],
            Some(super::PresentMode::FifoRelaxed) => vec![vk::PresentModeKHR::FIFO_RELAXED],
            Some(super::PresentMode::Immediate) => vec![vk::PresentModeKHR::IMMEDIATE],
            Some(super::PresentMode::Mailbox) => vec![vk::PresentModeKHR::MAILBOX],
            None => vec![vk::PresentModeKHR::MAILBOX, vk::PresentModeKHR::FIFO],
        };
        let present_mode = wanted.into_iter().find(|mode| present_modes.contains(mode)).unwrap_or(vk::PresentModeKHR::FIFO);
        self.waits = matches!(present_mode, vk::PresentModeKHR::FIFO | vk::PresentModeKHR::FIFO_RELAXED);
        if self.mode.replace(present_mode) != Some(present_mode) {
            let name = |mode: vk::PresentModeKHR| match mode {
                vk::PresentModeKHR::FIFO => "fifo".to_owned(),
                vk::PresentModeKHR::MAILBOX => "mailbox".to_owned(),
                vk::PresentModeKHR::IMMEDIATE => "immediate".to_owned(),
                vk::PresentModeKHR::FIFO_RELAXED => "fifo relaxed".to_owned(),
                other => format!("mode {}", other.as_raw()),
            };
            let all: Vec<String> = present_modes.iter().copied().map(name).collect();
            log::info!("presenting in {} mode, of {}", name(present_mode), all.join(", "));
        }

        let old = self.swapchain;
        let info = vk::SwapchainCreateInfoKHR::default()
            .surface(self.surface)
            .min_image_count(image_count)
            .image_format(self.surface_format.format)
            .image_color_space(self.surface_format.color_space)
            .image_extent(extent)
            .image_array_layers(1)
            .image_usage(vk::ImageUsageFlags::COLOR_ATTACHMENT)
            .image_sharing_mode(vk::SharingMode::EXCLUSIVE)
            .pre_transform(if compositor_rotation {
                vk::SurfaceTransformFlagsKHR::IDENTITY
            } else {
                capabilities.current_transform
            })
            .composite_alpha(vk::CompositeAlphaFlagsKHR::OPAQUE)
            .present_mode(present_mode)
            .clipped(true)
            .old_swapchain(old);

        let swapchain = unsafe { self.swapchain_device.create_swapchain(&info, None) }
            .map_err(vk_fail("creating the swapchain"))?;

        self.destroy_swapchain_resources();
        if old != vk::SwapchainKHR::null() {
            unsafe { self.swapchain_device.destroy_swapchain(old, None) };
        }

        self.swapchain = swapchain;
        self.extent = extent;
        self.queued.restart();
        self.apply_hdr_metadata();

        let images = unsafe { self.swapchain_device.get_swapchain_images(swapchain) }
            .map_err(vk_fail("getting swapchain images"))?;

        for image in images {
            let view = unsafe {
                self.device.create_image_view(
                    &vk::ImageViewCreateInfo::default()
                        .image(image)
                        .view_type(vk::ImageViewType::TYPE_2D)
                        .format(self.surface_format.format)
                        .subresource_range(
                            vk::ImageSubresourceRange::default()
                                .aspect_mask(vk::ImageAspectFlags::COLOR)
                                .level_count(1)
                                .layer_count(1),
                        ),
                    None,
                )
            }
            .map_err(vk_fail("creating a swapchain image view"))?;

            let attachments = [view];
            let framebuffer = unsafe {
                self.device.create_framebuffer(
                    &vk::FramebufferCreateInfo::default()
                        .render_pass(self.render_pass)
                        .attachments(&attachments)
                        .width(extent.width)
                        .height(extent.height)
                        .layers(1),
                    None,
                )
            }
            .map_err(vk_fail("creating a framebuffer"))?;
            let finished = unsafe { self.device.create_semaphore(&vk::SemaphoreCreateInfo::default(), None) }
                .map_err(vk_fail("creating a semaphore"))?;

            self.image_views.push(view);
            self.framebuffers.push(framebuffer);
            self.render_finished.push(finished);
        }

        self.stale = false;
        Ok(())
    }

    fn destroy_swapchain_resources(&mut self) {
        unsafe {
            for framebuffer in self.framebuffers.drain(..) {
                self.device.destroy_framebuffer(framebuffer, None);
            }
            for view in self.image_views.drain(..) {
                self.device.destroy_image_view(view, None);
            }
            for semaphore in self.render_finished.drain(..) {
                self.device.destroy_semaphore(semaphore, None);
            }
        }
    }

    /// copies pixels into a screen's staging buffer, reallocating the image if the size changed
    fn upload(&mut self, index: usize, image: &ScreenImage<'_>) -> Result<(), PresentError> {
        if self.screens[index].width != image.width || self.screens[index].height != image.height
        {
            unsafe { self.device.device_wait_idle() }.map_err(vk_fail("waiting for idle"))?;
            let old = std::mem::replace(
                &mut self.screens[index],
                Screen::new(
                    &self.device,
                    &self.memory_properties,
                    self.descriptor_pool,
                    self.descriptor_layout,
                    self.sampler,
                    image.width,
                    image.height,
                )?,
            );
            old.destroy(&self.device, self.descriptor_pool);
        }

        let screen = &mut self.screens[index];
        let bytes = (image.width * image.height * 4) as usize;
        let count = bytes.min(image.pixels.len());
        // safe bc the staging buffer is host visible, persistently mapped and at least bytes long,
        // and no command using it is in flight since the frame's fence got waited on first
        unsafe {
            std::ptr::copy_nonoverlapping(image.pixels.as_ptr(), screen.staging_mapping, count);
        }
        screen.dirty = true;
        screen.showing = true;
        Ok(())
    }

    /// the device, for the renderer to draw on, when it can share it
    #[cfg(target_os = "android")]
    pub fn android_device_info(&self) -> String {
        crate::instance::android_device(&self.instance, self.physical_device)
    }

    /// lets go of the window, which Android takes back when the app goes to
    /// the background: the swapchain and surface go, the device and the
    /// screens stay, and nothing is presented till `attach`
    #[cfg(target_os = "android")]
    pub fn detach(&mut self) {
        unsafe {
            let _ = self.device.device_wait_idle();
            self.destroy_swapchain_resources();
            if self.swapchain != vk::SwapchainKHR::null() {
                self.swapchain_device.destroy_swapchain(self.swapchain, None);
                self.swapchain = vk::SwapchainKHR::null();
            }
            if self.surface != vk::SurfaceKHR::null() {
                self.surface_instance.destroy_surface(self.surface, None);
                self.surface = vk::SurfaceKHR::null();
            }
        }
    }

    /// presents to a new window after `detach`, on the same device, so the
    /// renderer's images still show straight from it
    #[cfg(target_os = "android")]
    pub fn attach(&mut self, window: &(impl HasDisplayHandle + HasWindowHandle), size: (u32, u32)) -> Result<(), PresentError> {
        let display = window.display_handle().map_err(|e| fail(format!("no display handle: {e}")))?;
        let handle = window.window_handle().map_err(|e| fail(format!("no window handle: {e}")))?;
        let surface = unsafe { ash_window::create_surface(&self._entry, &self.instance, display.as_raw(), handle.as_raw(), None) }
            .map_err(vk_fail("creating the surface"))?;
        let supported = unsafe {
            self.surface_instance.get_physical_device_surface_support(self.physical_device, self.queue_family, surface)
        }
        .unwrap_or(false);
        if !supported {
            unsafe { self.surface_instance.destroy_surface(surface, None) };
            return Err(fail("the new window can't be presented to".to_owned()));
        }
        self.surface = surface;
        self.window = (size.0.max(1), size.1.max(1));
        self.stale = true;
        Ok(())
    }

    pub fn shared_device(&self) -> Option<Arc<SharedDevice>> {
        self.shared.clone()
    }

    /// does a present wait for the display, instead of handing the frame over and moving on
    pub fn waits_for_display(&self) -> bool {
        self.waits
    }

    /// presents in this mode from the next frame on, rebuilding the swapchain; None for the default, mailbox where
    /// there's one. a mode the driver lacks falls back to FIFO
    pub fn set_present_mode(&mut self, mode: Option<super::PresentMode>) {
        if self.preferred != mode {
            self.preferred = mode;
            self.stale = true;
        }
    }

    /// Whether the Vulkan surface advertises an HDR swapchain format/color space.
    pub fn hdr_supported(&self) -> bool {
        self.hdr_supported
    }

    /// Asks the surface again whether it has HDR, which asks the display server. Says if that changed.
    pub fn check_hdr_support(&mut self) -> bool {
        let found = choose_format(&self.surface_instance, self.physical_device, self.surface, false);
        let Ok((_, _, is_supported)) = found else { return false };
        std::mem::replace(&mut self.hdr_supported, is_supported) != is_supported
    }

    /// The swapchain's active HDR output encoding mode.
    pub fn hdr_output_mode(&self) -> HdrOutputMode {
        self.output_mode
    }

    /// Updates HDR output configuration. Toggling `enabled` rebuilds the swapchain live on the next frame;
    /// luminance slider adjustments take effect immediately via push constants and HDR metadata.
    pub fn set_hdr(&mut self, config: HdrConfig) {
        let enabled_changed = config.enabled != self.hdr_config.enabled;
        let metadata_changed = (config.peak_nits - self.hdr_config.peak_nits).abs() > 0.5
            || (config.paper_white_nits - self.hdr_config.paper_white_nits).abs() > 0.5;
        self.hdr_config = config;
        if let Some(painter) = &mut self.overlay {
            painter.set_ui_nits(config.ui_nits);
        }
        if enabled_changed {
            self.stale = true;
        } else if metadata_changed {
            self.apply_hdr_metadata();
        }
    }

    fn apply_hdr_metadata(&self) {
        if self.output_mode == HdrOutputMode::Sdr || self.swapchain == vk::SwapchainKHR::null() {
            return;
        }
        let Some(ext) = &self.hdr_metadata else { return };
        let (r, g, b) = match self.output_mode {
            HdrOutputMode::Hdr10Pq => (
                vk::XYColorEXT { x: 0.708, y: 0.292 },
                vk::XYColorEXT { x: 0.170, y: 0.797 },
                vk::XYColorEXT { x: 0.131, y: 0.046 },
            ),
            HdrOutputMode::ScRgbLinear | HdrOutputMode::Sdr => (
                vk::XYColorEXT { x: 0.640, y: 0.330 },
                vk::XYColorEXT { x: 0.300, y: 0.600 },
                vk::XYColorEXT { x: 0.150, y: 0.060 },
            ),
        };
        let meta = vk::HdrMetadataEXT::default()
            .display_primary_red(r)
            .display_primary_green(g)
            .display_primary_blue(b)
            .white_point(vk::XYColorEXT { x: 0.3127, y: 0.3290 })
            .max_luminance(self.hdr_config.peak_nits.max(80.0))
            .min_luminance(0.001)
            .max_content_light_level(self.hdr_config.peak_nits.max(80.0))
            .max_frame_average_light_level(self.hdr_config.paper_white_nits.max(80.0));
        // SAFETY: `self.swapchain` belongs to this device and `VK_EXT_hdr_metadata` is enabled.
        unsafe { ext.set_hdr_metadata(&[self.swapchain], &[meta]) };
    }

    /// what showing the last frame waited for
    pub fn waited(&self) -> Waited {
        self.waited
    }

    /// puts the bottom screen on a second display the compositor leases (a dual-screen handheld's lower panel in
    /// gamescope), the window shows the top screen alone while it's there,
    /// w/o one, or in a build w/o the lease code, the screens stay as they are
    pub fn set_second_display(&mut self, wanted: bool) {
        #[cfg(drm_lease)]
        self.second.set_wanted(wanted);
        #[cfg(not(drm_lease))]
        let _ = wanted;
    }

    /// does the bottom screen show on the second display
    pub fn second_display_shown(&self) -> bool {
        #[cfg(drm_lease)]
        return self.second.panel().is_some();
        #[cfg(not(drm_lease))]
        false
    }

    /// where a finger on the second display touches the bottom screen, in its 320x240,
    /// None w/o a finger on the bottom screen there or w/o the second display
    pub fn second_display_touch(&self) -> Option<(u16, u16)> {
        #[cfg(drm_lease)]
        return self.second.panel().zip(super::drm_lease::touch()).and_then(|(panel, at)| panel.touch(at, self.integer));
        #[cfg(not(drm_lease))]
        None
    }

    /// how the window arranges the screens, the top one alone while the bottom one is on the second display
    fn window_arrangement(&self) -> ScreenLayout {
        if self.second_display_shown() { ScreenLayout::TopOnly } else { self.arrangement }
    }

    /// what the second display's panel is made w/ and drawn on
    #[cfg(drm_lease)]
    fn panel_device(&self) -> vulkan_panel::Device<'_> {
        vulkan_panel::Device {
            entry: &self._entry,
            instance: &self.instance,
            surface_instance: &self.surface_instance,
            swapchain_device: &self.swapchain_device,
            physical: self.physical_device,
            queue_family: self.queue_family,
            device: &self.device,
            descriptor_layout: self.descriptor_layout,
        }
    }

    /// shows the panel's picture drawn this frame
    #[cfg(drm_lease)]
    fn present_panel(&mut self, image_index: Option<u32>) {
        let (Some(index), Some(panel)) = (image_index, self.second.panel()) else { return };
        let wait = [panel.finished(index)];
        let swapchains = [panel.swapchain()];
        let indices = [index];
        let present = vk::PresentInfoKHR::default().wait_semaphores(&wait).swapchains(&swapchains).image_indices(&indices);
        // safe bc the image was acquired this frame and its picture's submitted w/ the semaphore waited on
        if let Err(error) = unsafe { self.swapchain_device.queue_present(self.queue, &present) } {
            log::error!("presenting on the second display: {error}");
            self.second.lose();
        }
    }

    /// what a screen gets drawn from this frame, pixels uploaded to its own image or one of the renderer's images the frame's set points at
    fn source(&mut self, index: usize, image: &ScreenImage<'_>) -> Result<Source, PresentError> {
        if let Some(gpu) = image.gpu {
            self.screens[index].showing = false;
            let info = [vk::DescriptorImageInfo::default()
                .sampler(self.sampler)
                .image_view(gpu.view)
                .image_layout(vk::ImageLayout::GENERAL)];
            let write = vk::WriteDescriptorSet::default()
                .dst_set(self.gpu_sets[self.frame][index])
                .dst_binding(0)
                .descriptor_type(vk::DescriptorType::COMBINED_IMAGE_SAMPLER)
                .image_info(&info);
            // safe bc the frame's fence was waited on, so no command using the set is in flight
            unsafe { self.device.update_descriptor_sets(&[write], &[]) };
            return Ok(Source::Gpu(gpu));
        }
        if !image.is_empty() {
            self.upload(index, image)?;
            return Ok(Source::Own);
        }
        let screen = &self.screens[index];
        Ok(if screen.initialized && screen.showing { Source::Own } else { Source::Nothing })
    }

    /// points the frame's 3D set at the top screen's two pictures, wherever each gets drawn from
    fn write_stereo_set(&self, sources: &[Source; 3]) {
        let view = |index: usize| match sources[index] {
            Source::Gpu(gpu) => Some((gpu.view, vk::ImageLayout::GENERAL)),
            Source::Own => Some((self.screens[index].view, vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)),
            Source::Nothing => None,
        };
        let (Some(left), Some(right)) = (view(0), view(2)) else { return };
        let infos = [left, right]
            .map(|(view, layout)| [vk::DescriptorImageInfo::default().sampler(self.sampler).image_view(view).image_layout(layout)]);
        let writes = [0, 1].map(|binding| {
            vk::WriteDescriptorSet::default()
                .dst_set(self.stereo_sets[self.frame])
                .dst_binding(binding as u32)
                .descriptor_type(vk::DescriptorType::COMBINED_IMAGE_SAMPLER)
                .image_info(&infos[binding])
        });
        // safe bc the frame's fence was waited on, so no command using the set is in flight
        unsafe { self.device.update_descriptor_sets(&writes, &[]) };
    }

    /// keeps the overlay's changes for the next frame drawn
    fn defer(&mut self, overlay: &Overlay) {
        if let Some(painter) = &mut self.overlay {
            painter.defer(overlay);
        }
    }

    fn record(
        &self,
        command_buffer: vk::CommandBuffer,
        framebuffer: vk::Framebuffer,
        painter: &mut OverlayPainter,
        overlay: &Overlay,
        sources: [Source; 3],
        right: bool,
        panel_image: Option<u32>,
    ) -> Result<(), PresentError> {
        let device = &self.device;
        unsafe {
            device
                .begin_command_buffer(
                    command_buffer,
                    &vk::CommandBufferBeginInfo::default()
                        .flags(vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT),
                )
                .expect("begin command buffer");
        }
        painter.upload(device, &self.memory_properties, command_buffer, self.frame, overlay)?;
        unsafe {

            for screen in &self.screens {
                if !screen.dirty {
                    continue;
                }
                let old_layout = if screen.initialized {
                    vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL
                } else {
                    vk::ImageLayout::UNDEFINED
                };
                transition(
                    device,
                    command_buffer,
                    screen.image,
                    old_layout,
                    vk::ImageLayout::TRANSFER_DST_OPTIMAL,
                );

                device.cmd_copy_buffer_to_image(
                    command_buffer,
                    screen.staging,
                    screen.image,
                    vk::ImageLayout::TRANSFER_DST_OPTIMAL,
                    &[vk::BufferImageCopy::default()
                        .image_subresource(
                            vk::ImageSubresourceLayers::default()
                                .aspect_mask(vk::ImageAspectFlags::COLOR)
                                .layer_count(1),
                        )
                        .image_extent(vk::Extent3D {
                            width: screen.width,
                            height: screen.height,
                            depth: 1,
                        })],
                );

                transition(
                    device,
                    command_buffer,
                    screen.image,
                    vk::ImageLayout::TRANSFER_DST_OPTIMAL,
                    vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL,
                );
            }

            // the renderer's work came first on the queue, its images get read once what it wrote is there
            if sources.iter().any(|source| matches!(source, Source::Gpu(_))) {
                let barrier = vk::MemoryBarrier::default()
                    .src_access_mask(vk::AccessFlags::MEMORY_WRITE)
                    .dst_access_mask(vk::AccessFlags::SHADER_READ);
                device.cmd_pipeline_barrier(
                    command_buffer,
                    vk::PipelineStageFlags::ALL_COMMANDS,
                    vk::PipelineStageFlags::FRAGMENT_SHADER,
                    vk::DependencyFlags::empty(),
                    &[barrier],
                    &[],
                    &[],
                );
            }

            let clear = [vk::ClearValue {
                color: vk::ClearColorValue {
                    float32: [0.0, 0.0, 0.0, 1.0],
                },
            }];
            device.cmd_begin_render_pass(
                command_buffer,
                &vk::RenderPassBeginInfo::default()
                    .render_pass(self.render_pass)
                    .framebuffer(framebuffer)
                    .render_area(vk::Rect2D {
                        offset: vk::Offset2D { x: 0, y: 0 },
                        extent: self.extent,
                    })
                    .clear_values(&clear),
                vk::SubpassContents::INLINE,
            );
            // each screen's set, place in its image, and transfer space
            let crop = |index: usize| match sources[index] {
                Source::Nothing => None,
                Source::Own => Some((self.screens[index].descriptor, WHOLE, false)),
                Source::Gpu(gpu) => {
                    let [x, y, width, height] = gpu.area;
                    let [left, top, right, bottom] = gpu.bounds;
                    Some((
                        self.gpu_sets[self.frame][index],
                        [x, y, width, height, left, top, right, bottom],
                        gpu.transfer == ScreenTransfer::ExtendedSrgb,
                    ))
                }
            };
            let output_mode = shader_output_mode(self.surface_format.format, self.output_mode) as i32;
            let paper_white = self.hdr_config.paper_white_nits.max(80.0);
            let places = place(self.extent.width, self.extent.height, self.window_arrangement(), self.orientation, self.top_size, self.integer, self.stereo, right);
            for (viewport, shown) in places {
                let index = match shown {
                    Shown::Top | Shown::Both => 0,
                    Shown::Bottom => 1,
                    Shown::Right => 2,
                };
                let Some((descriptor, area, is_hdr)) = crop(index) else { continue };
                let mut constants = screen_constants(&area, self.filter, output_mode, is_hdr, paper_white);
                let (pipeline, layout, set) = if shown == Shown::Both {
                    // then how the eyes show, and the right eye's place
                    let Some((_, right, right_hdr)) = crop(2) else { continue };
                    let stereo = if self.stereo.mode == StereoMode::Anaglyph { 1i32 } else { 2 };
                    for word in [stereo, self.stereo.swap as i32, i32::from(right_hdr), 0] {
                        constants.extend_from_slice(&word.to_le_bytes());
                    }
                    constants.extend(right.iter().flat_map(|c| c.to_le_bytes()));
                    (self.stereo_pipeline, self.stereo_pipeline_layout, self.stereo_sets[self.frame])
                } else {
                    (self.pipeline, self.pipeline_layout, descriptor)
                };
                set_viewport(device, command_buffer, viewport, self.extent);
                device.cmd_bind_pipeline(command_buffer, vk::PipelineBindPoint::GRAPHICS, pipeline);
                device.cmd_bind_descriptor_sets(command_buffer, vk::PipelineBindPoint::GRAPHICS, layout, 0, &[set], &[]);
                device.cmd_push_constants(command_buffer, layout, vk::ShaderStageFlags::VERTEX, VERT_CONSTANTS_OFFSET, &self.orientation.clockwise_angle().to_le_bytes());
                device.cmd_push_constants(command_buffer, layout, vk::ShaderStageFlags::FRAGMENT, FRAG_CONSTANTS_OFFSET, &constants);
                device.cmd_draw(command_buffer, 3, 1, 0, 0);
            }

            painter.draw(device, command_buffer, self.frame, overlay, self.extent);
            device.cmd_end_render_pass(command_buffer);
            #[cfg(drm_lease)]
            if let (Some(index), Some(panel)) = (panel_image, self.second.panel()) {
                let encoding = shader_output_mode(panel.format(), HdrOutputMode::Sdr) as i32;
                let picture = crop(1).map(|(set, area, is_hdr)| (set, screen_constants(&area, self.filter, encoding, is_hdr, paper_white)));
                panel.record(device, command_buffer, index, picture, self.integer);
            }
            #[cfg(not(drm_lease))]
            let _ = panel_image;
            device.end_command_buffer(command_buffer).expect("end command buffer");
        }
        Ok(())
    }
}

impl Presenter for VulkanPresenter {
    fn name(&self) -> &'static str {
        "vulkan"
    }

    fn present(
        &mut self,
        top: ScreenImage<'_>,
        bottom: ScreenImage<'_>,
        right: ScreenImage<'_>,
        overlay: &Overlay,
    ) -> Result<(), PresentError> {
        self.waited = Waited::default();
        #[cfg(drm_lease)]
        {
            let mut second = std::mem::take(&mut self.second);
            second.update(&self.panel_device());
            self.second = second;
        }
        if self.stale {
            // the swapchain no longer matches the window
            // rebuilding it is what lets a minimized window come back, while minimized the surface has no size,
            // nothing gets built, and stale stays set till the window's restored to a size again,
            // so the guard below for an empty extent must not come first
            self.defer(overlay);
            unsafe { self.device.device_wait_idle() }.map_err(vk_fail("waiting for idle"))?;
            self.build_swapchain()?;
            if self.extent.width == 0 || self.extent.height == 0 {
                // still minimized, keep waiting for a size
                return Ok(());
            }
            return Err(PresentError::OutOfDate);
        }
        if self.extent.width == 0 || self.extent.height == 0 {
            self.defer(overlay);
            return Ok(());
        }

        let frame = self.frame;
        let fence = self.in_flight[frame];
        let start = Instant::now();
        unsafe {
            let _span = slow_frames::span(Kind::GpuWait, 1, 0);
            self.device
                .wait_for_fences(&[fence], true, u64::MAX)
                .map_err(vk_fail("waiting for a fence"))?;
        }
        self.waited.gpu = start.elapsed();

        let start = Instant::now();
        let acquired = unsafe {
            let _span = slow_frames::span(Kind::DisplayWait, 0, 0);
            self.swapchain_device.acquire_next_image(
                self.swapchain,
                u64::MAX,
                self.image_available[frame],
                vk::Fence::null(),
            )
        };
        self.waited.display = start.elapsed();
        let (image_index, suboptimal) = match acquired {
            Ok(result) => result,
            Err(vk::Result::ERROR_OUT_OF_DATE_KHR) => {
                self.stale = true;
                self.defer(overlay);
                return Err(PresentError::OutOfDate);
            }
            Err(error) => {
                self.defer(overlay);
                return Err(vk_fail("acquiring an image")(error));
            }
        };

        // only reset the fence once we know we're going to submit
        unsafe {
            self.device
                .reset_fences(&[fence])
                .map_err(vk_fail("resetting a fence"))?;
        }

        // the second display's image, w/o waiting for one, the picture goes unshown there when none is free yet
        #[cfg(drm_lease)]
        let panel_image = match self.second.panel().map(|panel| panel.acquire(&self.swapchain_device, frame)) {
            Some(Ok(index)) => index,
            Some(Err(error)) => {
                log::error!("acquiring an image of the second display: {error}");
                self.second.lose();
                None
            }
            None => None,
        };
        #[cfg(not(drm_lease))]
        let panel_image: Option<u32> = None;

        for screen in &mut self.screens {
            screen.dirty = false;
        }
        // the right eye's picture shows only in a frame that has one
        let has_right = !right.is_empty();
        let sources = [self.source(0, &top)?, self.source(1, &bottom)?, self.source(2, &right)?];
        if has_right && matches!(self.stereo.mode, StereoMode::Anaglyph | StereoMode::Interlaced) {
            self.write_stereo_set(&sources);
        }

        let command_buffer = self.command_buffers[frame];
        unsafe {
            self.device
                .reset_command_buffer(command_buffer, vk::CommandBufferResetFlags::empty())
                .map_err(vk_fail("resetting a command buffer"))?;
        }
        // the painter gets taken out while it records, since it and the presenter are both borrowed
        let mut painter = self.overlay.take().expect("the overlay painter lives as long as the presenter");
        painter.begin_frame(&self.device, frame);
        let recorded = self.record(command_buffer, self.framebuffers[image_index as usize], &mut painter, overlay, sources, has_right, panel_image);
        painter.free(frame, overlay);
        self.overlay = Some(painter);
        recorded?;

        for screen in &mut self.screens {
            if screen.dirty {
                screen.initialized = true;
            }
        }

        #[cfg_attr(not(drm_lease), allow(unused_mut))]
        let mut wait = vec![self.image_available[frame]];
        #[cfg_attr(not(drm_lease), allow(unused_mut))]
        let mut signal = vec![self.render_finished[image_index as usize]];
        #[cfg(drm_lease)]
        if let (Some(index), Some(panel)) = (panel_image, self.second.panel()) {
            wait.push(panel.available(frame));
            signal.push(panel.finished(index));
        }
        let stages = [vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT; 2];
        let buffers = [command_buffer];
        let submit = vk::SubmitInfo::default()
            .wait_semaphores(&wait)
            .wait_dst_stage_mask(&stages[..wait.len()])
            .command_buffers(&buffers)
            .signal_semaphores(&signal);
        unsafe {
            self.device
                .queue_submit(self.queue, &[submit], fence)
                .map_err(vk_fail("submitting"))?;
        }

        let swapchains = [self.swapchain];
        let indices = [image_index];
        let ids = [self.queued.next()];
        let mut numbered = vk::PresentIdKHR::default().present_ids(&ids);
        let mut present = vk::PresentInfoKHR::default()
            .wait_semaphores(&signal[..1])
            .swapchains(&swapchains)
            .image_indices(&indices);
        if self.present_wait.is_some() {
            present = present.push_next(&mut numbered);
        }
        let start = Instant::now();
        let result = unsafe {
            let _span = slow_frames::span(Kind::DisplayWait, 1, 0);
            self.swapchain_device.queue_present(self.queue, &present)
        };
        self.waited.display += start.elapsed();
        #[cfg(drm_lease)]
        self.present_panel(panel_image);

        self.frame = (self.frame + 1) % FRAMES_IN_FLIGHT;
        if let (Some(shown), true, Ok(_)) = (&self.present_wait, self.waits, &result) {
            if let Some(id) = self.queued.awaited() {
                let _span = slow_frames::span(Kind::DisplayWait, 2, 0);
                let start = Instant::now();
                // SAFETY: the swapchain is this presenter's, and was presented the picture with this number.
                // An error is the swapchain's, and the next present reports it.
                if unsafe { shown.wait_for_present(self.swapchain, id, SHOWN_WITHIN.as_nanos() as u64) } == Err(vk::Result::TIMEOUT) {
                    self.queued.unwaited = UNWAITED;
                }
                self.waited.display += start.elapsed();
            }
        }

        match result {
            // Android can report SUBOPTIMAL on every rotated frame with
            // compositor rotation. SurfaceHolder drives resize there. A real
            // OUT_OF_DATE still invalidates the swapchain on either call.
            Ok(_) if cfg!(target_os = "android") => Ok(()),
            Ok(false) if !suboptimal => Ok(()),
            Ok(_) => {
                self.stale = true;
                Ok(())
            }
            Err(vk::Result::ERROR_OUT_OF_DATE_KHR) => {
                self.stale = true;
                Err(PresentError::OutOfDate)
            }
            Err(error) => Err(vk_fail("presenting")(error)),
        }
    }

    fn resize(&mut self, width: u32, height: u32) {
        self.window = (width.max(1), height.max(1));
        self.stale = true;
    }

    fn set_layout(&mut self, arrangement: ScreenLayout) {
        self.arrangement = arrangement;
    }

    fn set_orientation(&mut self, orientation: ScreenOrientation) {
        self.orientation = orientation;
    }

    fn set_top_size(&mut self, size: super::TopSize) {
        self.top_size = size;
    }

    fn set_scaling(&mut self, filter: ScreenFilter, integer: bool) {
        self.filter = filter;
        self.integer = integer;
    }

    fn set_stereo(&mut self, stereo: Stereo) {
        self.stereo = stereo;
    }
}

impl Drop for VulkanPresenter {
    fn drop(&mut self) {
        #[cfg(drm_lease)]
        {
            let mut second = std::mem::take(&mut self.second);
            second.close(&self.panel_device());
        }
        unsafe {
            let _ = self.device.device_wait_idle();
            for screen in std::mem::replace(&mut self.screens, [Screen::null(), Screen::null(), Screen::null()]) {
                screen.destroy(&self.device, self.descriptor_pool);
            }
            self.destroy_swapchain_resources();
            if self.swapchain != vk::SwapchainKHR::null() {
                self.swapchain_device.destroy_swapchain(self.swapchain, None);
            }
            for semaphore in self.image_available.drain(..) {
                self.device.destroy_semaphore(semaphore, None);
            }
            for fence in self.in_flight.drain(..) {
                self.device.destroy_fence(fence, None);
            }
            if let Some(mut painter) = self.overlay.take() {
                painter.destroy(&self.device);
            }
            self.device.destroy_command_pool(self.command_pool, None);
            self.device.destroy_sampler(self.sampler, None);
            self.device.destroy_pipeline(self.pipeline, None);
            self.device.destroy_pipeline_layout(self.pipeline_layout, None);
            self.device.destroy_pipeline(self.stereo_pipeline, None);
            self.device.destroy_pipeline_layout(self.stereo_pipeline_layout, None);
            self.device.destroy_descriptor_set_layout(self.stereo_layout, None);
            self.device
                .destroy_descriptor_pool(self.descriptor_pool, None);
            self.device
                .destroy_descriptor_set_layout(self.descriptor_layout, None);
            self.device.destroy_render_pass(self.render_pass, None);
            // a shared device and its instance go w/ the last of the renderer and this, the surface b4
            if self.shared.is_none() {
                self.device.destroy_device(None);
            }
            if self.surface != vk::SurfaceKHR::null() {
                self.surface_instance.destroy_surface(self.surface, None);
            }
            if self.shared.is_none() {
                self.instance.destroy_instance(None);
            }
        }
        let _ = self.queue_family;
    }
}

// setup helpers

fn pick_device(
    instance: &ash::Instance,
    surface_instance: &ash::khr::surface::Instance,
    surface: vk::SurfaceKHR,
) -> Result<(vk::PhysicalDevice, u32), PresentError> {
    let devices = unsafe { instance.enumerate_physical_devices() }
        .map_err(vk_fail("enumerating devices"))?;

    let mut best: Option<(vk::PhysicalDevice, u32, u32)> = None;
    for device in devices {
        let families = unsafe { instance.get_physical_device_queue_family_properties(device) };
        for (index, family) in families.iter().enumerate() {
            if !family.queue_flags.contains(vk::QueueFlags::GRAPHICS) {
                continue;
            }
            let supported = unsafe {
                surface_instance.get_physical_device_surface_support(
                    device,
                    index as u32,
                    surface,
                )
            }
            .unwrap_or(false);
            if !supported {
                continue;
            }
            // prefer a discrete GPU, then integrated, then whatever
            let properties = unsafe { instance.get_physical_device_properties(device) };
            let score = match properties.device_type {
                vk::PhysicalDeviceType::DISCRETE_GPU => 3,
                vk::PhysicalDeviceType::INTEGRATED_GPU => 2,
                _ => 1,
            };
            if best.is_none_or(|(_, _, current)| score > current) {
                best = Some((device, index as u32, score));
            }
            break;
        }
    }

    best.map(|(device, family, _)| (device, family))
        .ok_or_else(|| fail("no Vulkan device can present to this window"))
}

fn shader_output_mode(format: vk::Format, mode: HdrOutputMode) -> u32 {
    match mode {
        HdrOutputMode::Hdr10Pq => 2,
        HdrOutputMode::ScRgbLinear => 3,
        HdrOutputMode::Sdr => {
            if matches!(format, vk::Format::B8G8R8A8_SRGB | vk::Format::R8G8B8A8_SRGB) {
                1
            } else {
                0
            }
        }
    }
}

pub(super) fn choose_format(
    surface_instance: &ash::khr::surface::Instance,
    physical_device: vk::PhysicalDevice,
    surface: vk::SurfaceKHR,
    want_hdr: bool,
) -> Result<(vk::SurfaceFormatKHR, HdrOutputMode, bool), PresentError> {
    let formats = unsafe {
        surface_instance.get_physical_device_surface_formats(physical_device, surface)
    }
    .map_err(vk_fail("querying surface formats"))?;

    let pq = formats.iter().copied().find(|f| {
        matches!(
            f.format,
            vk::Format::A2B10G10R10_UNORM_PACK32 | vk::Format::A2R10G10B10_UNORM_PACK32
        ) && f.color_space == vk::ColorSpaceKHR::HDR10_ST2084_EXT
    });
    let scrgb = formats.iter().copied().find(|f| {
        f.format == vk::Format::R16G16B16A16_SFLOAT
            && f.color_space == vk::ColorSpaceKHR::EXTENDED_SRGB_LINEAR_EXT
    });
    let hdr_supported = pq.is_some() || scrgb.is_some();

    if want_hdr {
        let prefer_scrgb = match std::env::var("ZAKURO_HDR_FORMAT").as_deref() {
            Ok("scrgb" | "SCRGB") => true,
            Ok("pq" | "PQ" | "hdr10" | "HDR10") => false,
            _ => cfg!(windows),
        };
        let picked = if prefer_scrgb {
            scrgb
                .map(|f| (f, HdrOutputMode::ScRgbLinear))
                .or_else(|| pq.map(|f| (f, HdrOutputMode::Hdr10Pq)))
        } else {
            pq.map(|f| (f, HdrOutputMode::Hdr10Pq))
                .or_else(|| scrgb.map(|f| (f, HdrOutputMode::ScRgbLinear)))
        };
        if let Some((fmt, mode)) = picked {
            return Ok((fmt, mode, true));
        }
        log::warn!("HDR requested, but the Vulkan surface exposes no HDR10 or scRGB format; staying in SDR");
    }

    // the emulator makes straight sRGB ish bytes, so an UNORM target keeps them looking like the console does
    let sdr = formats
        .iter()
        .copied()
        .find(|f| {
            f.format == vk::Format::B8G8R8A8_UNORM
                && f.color_space == vk::ColorSpaceKHR::SRGB_NONLINEAR
        })
        .or_else(|| formats.first().copied())
        .ok_or_else(|| fail("the surface reports no formats"))?;
    Ok((sdr, HdrOutputMode::Sdr, hdr_supported))
}

pub(super) fn create_render_pass(
    device: &ash::Device,
    format: vk::Format,
) -> Result<vk::RenderPass, PresentError> {
    let attachments = [vk::AttachmentDescription::default()
        .format(format)
        .samples(vk::SampleCountFlags::TYPE_1)
        .load_op(vk::AttachmentLoadOp::CLEAR)
        .store_op(vk::AttachmentStoreOp::STORE)
        .stencil_load_op(vk::AttachmentLoadOp::DONT_CARE)
        .stencil_store_op(vk::AttachmentStoreOp::DONT_CARE)
        .initial_layout(vk::ImageLayout::UNDEFINED)
        .final_layout(vk::ImageLayout::PRESENT_SRC_KHR)];

    let color = [vk::AttachmentReference::default()
        .attachment(0)
        .layout(vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL)];
    let subpasses = [vk::SubpassDescription::default()
        .pipeline_bind_point(vk::PipelineBindPoint::GRAPHICS)
        .color_attachments(&color)];

    let dependencies = [vk::SubpassDependency::default()
        .src_subpass(vk::SUBPASS_EXTERNAL)
        .dst_subpass(0)
        .src_stage_mask(vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT)
        .dst_stage_mask(vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT)
        .dst_access_mask(vk::AccessFlags::COLOR_ATTACHMENT_WRITE)];

    unsafe {
        device.create_render_pass(
            &vk::RenderPassCreateInfo::default()
                .attachments(&attachments)
                .subpasses(&subpasses)
                .dependencies(&dependencies),
            None,
        )
    }
    .map_err(vk_fail("creating the render pass"))
}

/// a set of pictures the fragment shader samples, one, or the top screen's two for 3D
fn create_descriptor_layout(
    device: &ash::Device,
    pictures: u32,
) -> Result<vk::DescriptorSetLayout, PresentError> {
    let bindings: Vec<vk::DescriptorSetLayoutBinding> = (0..pictures)
        .map(|binding| {
            vk::DescriptorSetLayoutBinding::default()
                .binding(binding)
                .descriptor_type(vk::DescriptorType::COMBINED_IMAGE_SAMPLER)
                .descriptor_count(1)
                .stage_flags(vk::ShaderStageFlags::FRAGMENT)
        })
        .collect();
    unsafe {
        device.create_descriptor_set_layout(
            &vk::DescriptorSetLayoutCreateInfo::default().bindings(&bindings),
            None,
        )
    }
    .map_err(vk_fail("creating the descriptor set layout"))
}

pub(super) fn create_pipeline(
    device: &ash::Device,
    render_pass: vk::RenderPass,
    descriptor_layout: vk::DescriptorSetLayout,
    fragment_spirv: &[u8],
    constants_size: u32,
) -> Result<(vk::PipelineLayout, vk::Pipeline), PresentError> {
    let vertex = create_shader_module(device, VERTEX_SPIRV)?;
    let fragment = create_shader_module(device, fragment_spirv)?;

    let layouts = [descriptor_layout];
    let constants = [
        vk::PushConstantRange::default()
        .stage_flags(vk::ShaderStageFlags::VERTEX)
        .offset(VERT_CONSTANTS_OFFSET)
        .size(4),
        vk::PushConstantRange::default()
        .stage_flags(vk::ShaderStageFlags::FRAGMENT)
        .offset(FRAG_CONSTANTS_OFFSET)
        .size(constants_size)];
    let pipeline_layout = unsafe {
        device.create_pipeline_layout(
            &vk::PipelineLayoutCreateInfo::default()
                .set_layouts(&layouts)
                .push_constant_ranges(&constants),
            None,
        )
    }
    .map_err(vk_fail("creating the pipeline layout"))?;

    let stages = [
        vk::PipelineShaderStageCreateInfo::default()
            .stage(vk::ShaderStageFlags::VERTEX)
            .module(vertex)
            .name(c"main"),
        vk::PipelineShaderStageCreateInfo::default()
            .stage(vk::ShaderStageFlags::FRAGMENT)
            .module(fragment)
            .name(c"main"),
    ];

    // the vertex shader builds its own triangle, so there's no input state
    let vertex_input = vk::PipelineVertexInputStateCreateInfo::default();
    let assembly = vk::PipelineInputAssemblyStateCreateInfo::default()
        .topology(vk::PrimitiveTopology::TRIANGLE_LIST);
    let viewport_state = vk::PipelineViewportStateCreateInfo::default()
        .viewport_count(1)
        .scissor_count(1);
    let rasterization = vk::PipelineRasterizationStateCreateInfo::default()
        .polygon_mode(vk::PolygonMode::FILL)
        .cull_mode(vk::CullModeFlags::NONE)
        .front_face(vk::FrontFace::COUNTER_CLOCKWISE)
        .line_width(1.0);
    let multisample = vk::PipelineMultisampleStateCreateInfo::default()
        .rasterization_samples(vk::SampleCountFlags::TYPE_1);
    let blend_attachments = [vk::PipelineColorBlendAttachmentState::default()
        .color_write_mask(vk::ColorComponentFlags::RGBA)];
    let blend =
        vk::PipelineColorBlendStateCreateInfo::default().attachments(&blend_attachments);
    let dynamic_states = [vk::DynamicState::VIEWPORT, vk::DynamicState::SCISSOR];
    let dynamic =
        vk::PipelineDynamicStateCreateInfo::default().dynamic_states(&dynamic_states);

    let info = vk::GraphicsPipelineCreateInfo::default()
        .stages(&stages)
        .vertex_input_state(&vertex_input)
        .input_assembly_state(&assembly)
        .viewport_state(&viewport_state)
        .rasterization_state(&rasterization)
        .multisample_state(&multisample)
        .color_blend_state(&blend)
        .dynamic_state(&dynamic)
        .layout(pipeline_layout)
        .render_pass(render_pass)
        .subpass(0);

    let pipelines = unsafe {
        device.create_graphics_pipelines(vk::PipelineCache::null(), &[info], None)
    }
    .map_err(|(_, error)| vk_fail("creating the pipeline")(error))?;

    unsafe {
        device.destroy_shader_module(vertex, None);
        device.destroy_shader_module(fragment, None);
    }

    Ok((pipeline_layout, pipelines[0]))
}

pub(super) fn create_shader_module(
    device: &ash::Device,
    spirv: &[u8],
) -> Result<vk::ShaderModule, PresentError> {
    if !spirv.len().is_multiple_of(4) {
        return Err(fail("SPIR-V is not a whole number of words"));
    }
    let words: Vec<u32> = spirv
        .as_chunks::<4>().0.iter()
        .map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]]))
        .collect();
    unsafe {
        device.create_shader_module(
            &vk::ShaderModuleCreateInfo::default().code(&words),
            None,
        )
    }
    .map_err(vk_fail("creating a shader module"))
}

pub(super) fn find_memory_type(
    properties: &vk::PhysicalDeviceMemoryProperties,
    type_bits: u32,
    wanted: vk::MemoryPropertyFlags,
) -> Option<u32> {
    (0..properties.memory_type_count).find(|&i| {
        type_bits & (1 << i) != 0
            && properties.memory_types[i as usize]
                .property_flags
                .contains(wanted)
    })
}

pub(super) fn transition(
    device: &ash::Device,
    command_buffer: vk::CommandBuffer,
    image: vk::Image,
    from: vk::ImageLayout,
    to: vk::ImageLayout,
) {
    let (src_access, dst_access, src_stage, dst_stage) = match (from, to) {
        (vk::ImageLayout::UNDEFINED, vk::ImageLayout::TRANSFER_DST_OPTIMAL) => (
            vk::AccessFlags::empty(),
            vk::AccessFlags::TRANSFER_WRITE,
            vk::PipelineStageFlags::TOP_OF_PIPE,
            vk::PipelineStageFlags::TRANSFER,
        ),
        (vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL, vk::ImageLayout::TRANSFER_DST_OPTIMAL) => (
            vk::AccessFlags::SHADER_READ,
            vk::AccessFlags::TRANSFER_WRITE,
            vk::PipelineStageFlags::FRAGMENT_SHADER,
            vk::PipelineStageFlags::TRANSFER,
        ),
        _ => (
            vk::AccessFlags::TRANSFER_WRITE,
            vk::AccessFlags::SHADER_READ,
            vk::PipelineStageFlags::TRANSFER,
            vk::PipelineStageFlags::FRAGMENT_SHADER,
        ),
    };

    let barrier = vk::ImageMemoryBarrier::default()
        .old_layout(from)
        .new_layout(to)
        .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
        .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
        .image(image)
        .subresource_range(
            vk::ImageSubresourceRange::default()
                .aspect_mask(vk::ImageAspectFlags::COLOR)
                .level_count(1)
                .layer_count(1),
        )
        .src_access_mask(src_access)
        .dst_access_mask(dst_access);

    unsafe {
        device.cmd_pipeline_barrier(
            command_buffer,
            src_stage,
            dst_stage,
            vk::DependencyFlags::empty(),
            &[],
            &[],
            &[barrier],
        );
    }
}

/// the fragment shader's constants for a screen, its place in its image and its sample bounds, the filter,
/// then how the picture is encoded for the display
fn screen_constants(area: &[f32; 8], filter: ScreenFilter, output_mode: i32, is_hdr: bool, paper_white: f32) -> Vec<u8> {
    let mut constants: Vec<u8> = area.iter().flat_map(|c| c.to_le_bytes()).collect();
    constants.extend_from_slice(&filter.mode().to_le_bytes());
    constants.extend_from_slice(&output_mode.to_le_bytes());
    constants.extend_from_slice(&i32::from(is_hdr).to_le_bytes());
    constants.extend_from_slice(&paper_white.to_le_bytes());
    constants
}

pub(super) fn set_viewport(
    device: &ash::Device,
    command_buffer: vk::CommandBuffer,
    viewport: Viewport,
    extent: vk::Extent2D,
) {
    unsafe {
        device.cmd_set_viewport(
            command_buffer,
            0,
            &[vk::Viewport {
                x: viewport.x,
                y: viewport.y,
                width: viewport.width,
                height: viewport.height,
                min_depth: 0.0,
                max_depth: 1.0,
            }],
        );
        // the scissor has to be clamped to the framebuffer or validation complains when the window's smaller than the layout wants
        let x = viewport.x.max(0.0) as i32;
        let y = viewport.y.max(0.0) as i32;
        let width = (viewport.width as u32).min(extent.width.saturating_sub(x as u32));
        let height = (viewport.height as u32).min(extent.height.saturating_sub(y as u32));
        device.cmd_set_scissor(
            command_buffer,
            0,
            &[vk::Rect2D {
                offset: vk::Offset2D { x, y },
                extent: vk::Extent2D { width, height },
            }],
        );
    }
}

impl Screen {
    fn null() -> Screen {
        Screen {
            width: 0,
            height: 0,
            image: vk::Image::null(),
            memory: vk::DeviceMemory::null(),
            view: vk::ImageView::null(),
            staging: vk::Buffer::null(),
            staging_memory: vk::DeviceMemory::null(),
            staging_mapping: std::ptr::null_mut(),
            staging_size: 0,
            descriptor: vk::DescriptorSet::null(),
            initialized: false,
            dirty: false,
            showing: false,
        }
    }

    fn new(
        device: &ash::Device,
        memory_properties: &vk::PhysicalDeviceMemoryProperties,
        pool: vk::DescriptorPool,
        layout: vk::DescriptorSetLayout,
        sampler: vk::Sampler,
        width: u32,
        height: u32,
    ) -> Result<Screen, PresentError> {
        let size = (width as vk::DeviceSize) * (height as vk::DeviceSize) * 4;

        let image = unsafe {
            device.create_image(
                &vk::ImageCreateInfo::default()
                    .image_type(vk::ImageType::TYPE_2D)
                    .format(vk::Format::R8G8B8A8_UNORM)
                    .extent(vk::Extent3D {
                        width,
                        height,
                        depth: 1,
                    })
                    .mip_levels(1)
                    .array_layers(1)
                    .samples(vk::SampleCountFlags::TYPE_1)
                    .tiling(vk::ImageTiling::OPTIMAL)
                    .usage(vk::ImageUsageFlags::TRANSFER_DST | vk::ImageUsageFlags::SAMPLED)
                    .sharing_mode(vk::SharingMode::EXCLUSIVE)
                    .initial_layout(vk::ImageLayout::UNDEFINED),
                None,
            )
        }
        .map_err(vk_fail("creating a screen image"))?;

        let requirements = unsafe { device.get_image_memory_requirements(image) };
        let type_index = find_memory_type(
            memory_properties,
            requirements.memory_type_bits,
            vk::MemoryPropertyFlags::DEVICE_LOCAL,
        )
        .ok_or_else(|| fail("no device-local memory for a screen image"))?;
        let memory = unsafe {
            device.allocate_memory(
                &vk::MemoryAllocateInfo::default()
                    .allocation_size(requirements.size)
                    .memory_type_index(type_index),
                None,
            )
        }
        .map_err(vk_fail("allocating image memory"))?;
        unsafe { device.bind_image_memory(image, memory, 0) }
            .map_err(vk_fail("binding image memory"))?;

        let view = unsafe {
            device.create_image_view(
                &vk::ImageViewCreateInfo::default()
                    .image(image)
                    .view_type(vk::ImageViewType::TYPE_2D)
                    .format(vk::Format::R8G8B8A8_UNORM)
                    .subresource_range(
                        vk::ImageSubresourceRange::default()
                            .aspect_mask(vk::ImageAspectFlags::COLOR)
                            .level_count(1)
                            .layer_count(1),
                    ),
                None,
            )
        }
        .map_err(vk_fail("creating a screen image view"))?;

        let staging = unsafe {
            device.create_buffer(
                &vk::BufferCreateInfo::default()
                    .size(size)
                    .usage(vk::BufferUsageFlags::TRANSFER_SRC)
                    .sharing_mode(vk::SharingMode::EXCLUSIVE),
                None,
            )
        }
        .map_err(vk_fail("creating a staging buffer"))?;

        let staging_requirements = unsafe { device.get_buffer_memory_requirements(staging) };
        let staging_type = find_memory_type(
            memory_properties,
            staging_requirements.memory_type_bits,
            vk::MemoryPropertyFlags::HOST_VISIBLE | vk::MemoryPropertyFlags::HOST_COHERENT,
        )
        .ok_or_else(|| fail("no host-visible memory for a staging buffer"))?;
        let staging_memory = unsafe {
            device.allocate_memory(
                &vk::MemoryAllocateInfo::default()
                    .allocation_size(staging_requirements.size)
                    .memory_type_index(staging_type),
                None,
            )
        }
        .map_err(vk_fail("allocating staging memory"))?;
        unsafe { device.bind_buffer_memory(staging, staging_memory, 0) }
            .map_err(vk_fail("binding staging memory"))?;

        // mapped once and kept mapped, the buffer gets written every frame
        let staging_mapping = unsafe {
            device.map_memory(
                staging_memory,
                0,
                staging_requirements.size,
                vk::MemoryMapFlags::empty(),
            )
        }
        .map_err(vk_fail("mapping staging memory"))? as *mut u8;

        let layouts = [layout];
        let descriptors = unsafe {
            device.allocate_descriptor_sets(
                &vk::DescriptorSetAllocateInfo::default()
                    .descriptor_pool(pool)
                    .set_layouts(&layouts),
            )
        }
        .map_err(vk_fail("allocating a descriptor set"))?;
        let descriptor = descriptors[0];

        let image_info = [vk::DescriptorImageInfo::default()
            .sampler(sampler)
            .image_view(view)
            .image_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)];
        unsafe {
            device.update_descriptor_sets(
                &[vk::WriteDescriptorSet::default()
                    .dst_set(descriptor)
                    .dst_binding(0)
                    .descriptor_type(vk::DescriptorType::COMBINED_IMAGE_SAMPLER)
                    .image_info(&image_info)],
                &[],
            );
        }

        Ok(Screen {
            width,
            height,
            image,
            memory,
            view,
            staging,
            staging_memory,
            staging_mapping,
            staging_size: staging_requirements.size,
            descriptor,
            initialized: false,
            dirty: false,
            showing: false,
        })
    }

    fn destroy(self, device: &ash::Device, pool: vk::DescriptorPool) {
        if self.image == vk::Image::null() {
            return;
        }
        unsafe {
            let _ = device.free_descriptor_sets(pool, &[self.descriptor]);
            device.destroy_image_view(self.view, None);
            device.destroy_image(self.image, None);
            device.free_memory(self.memory, None);
            device.unmap_memory(self.staging_memory);
            device.destroy_buffer(self.staging, None);
            device.free_memory(self.staging_memory, None);
        }
        let _ = self.staging_size;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_picture_stays_queued_behind_the_one_waited_for() {
        let mut queued = Queued::default();
        queued.restart();
        // the first has none before it
        assert_eq!((queued.next(), queued.awaited()), (1, None));
        assert_eq!((queued.next(), queued.awaited()), (2, Some(1)));
        assert_eq!((queued.next(), queued.awaited()), (3, Some(2)));
        // a new swapchain never shows the old one's
        queued.restart();
        assert_eq!((queued.next(), queued.awaited()), (4, None));
        assert_eq!((queued.next(), queued.awaited()), (5, Some(4)));
    }

    #[test]
    fn a_window_nobody_sees_is_not_waited_for_each_time() {
        let mut queued = Queued::default();
        queued.restart();
        queued.next();
        queued.next();
        queued.unwaited = UNWAITED;
        for _ in 0..UNWAITED {
            queued.next();
            assert_eq!(queued.awaited(), None);
        }
        assert_eq!((queued.next(), queued.awaited()), (33, Some(32)));
    }
}
