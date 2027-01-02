//! Vulkan 1.3 with dynamic rendering and synchronization2.

use super::{
    Adapter, AdapterChoice, Api, Bindings, Blend, Buffer, BufferKind, Capabilities, Depth, Device,
    DeviceOptions, Dispatch, DrawCall, FRAMES, Format, MAX_SPANS, Pass, Pipeline, PipelineDesc,
    REPORT, Resource, Sampler, Slots, Targets, Texture, TextureDesc, VertexFormat, Work,
    bindings_of, check_dispatches, check_pass, spans,
};
use crate::{
    Error, Result,
    gpu::{Screen, ScreenDesc, Shown},
    shader::{Shader, Slot, SlotKind},
};
use ash::{ext, khr, vk};
use gpu_allocator::{
    MemoryLocation,
    vulkan::{Allocation, AllocationCreateDesc, AllocationScheme, Allocator, AllocatorCreateDesc},
};
use naga::ShaderStage;
use std::{
    collections::HashMap,
    ffi::{CStr, CString, c_char, c_void},
    mem::ManuallyDrop,
    sync::Mutex,
    time::Duration,
};

mod screen;

use screen::{Presenter, ScreenEntry};

const VALIDATION: &CStr = c"VK_LAYER_KHRONOS_validation";

impl From<vk::Result> for Error {
    fn from(error: vk::Result) -> Self {
        match error {
            vk::Result::ERROR_DEVICE_LOST => Self::Lost,
            _ => Self::Device(format!("Vulkan: {error}")),
        }
    }
}

/// Names the call that failed.
fn failed(call: &'static str) -> impl Fn(vk::Result) -> Error {
    move |error| match Error::from(error) {
        Error::Device(message) => Error::Device(format!("{call}: {message}")),
        other => other,
    }
}

/// Repeats a call of the Vulkan loader for as long as its answer is `INCOMPLETE`.
///
/// The Windows loader looks for drivers inside these calls. When another part of the process
/// creates a graphics device meanwhile, the search can come out as `INCOMPLETE`, also from calls
/// that return no list or only its length. The next search succeeds.
fn settled<T>(call: &'static str, attempt: impl Fn() -> Result<T, vk::Result>) -> Result<T> {
    const ATTEMPTS: u32 = 200;
    for _ in 1..ATTEMPTS {
        match attempt() {
            Err(vk::Result::INCOMPLETE) => std::thread::sleep(Duration::from_millis(1)),
            answer => return answer.map_err(failed(call)),
        }
    }
    attempt().map_err(failed(call))
}

impl From<gpu_allocator::AllocationError> for Error {
    fn from(error: gpu_allocator::AllocationError) -> Self {
        Self::Device(format!("Vulkan memory: {error}"))
    }
}

struct RawBuffer {
    buffer: vk::Buffer,
    memory: Allocation,
}

struct BufferEntry {
    kind: BufferKind,
    size: u64,
    /// One buffer, or one per frame in flight for dynamic contents.
    copies: Vec<RawBuffer>,
    /// The copy holding the latest contents of a dynamic vertex or index buffer.
    latest: usize,
    written: Option<u64>,
}

/// Last use of a target, to synchronise the next one against.
#[derive(Clone, Copy, PartialEq)]
struct Access {
    layout: vk::ImageLayout,
    stage: vk::PipelineStageFlags2,
    access: vk::AccessFlags2,
}

const UNUSED: Access = Access {
    layout: vk::ImageLayout::UNDEFINED,
    stage: vk::PipelineStageFlags2::NONE,
    access: vk::AccessFlags2::NONE,
};
const COPY_TO: Access = Access {
    layout: vk::ImageLayout::TRANSFER_DST_OPTIMAL,
    stage: vk::PipelineStageFlags2::COPY,
    access: vk::AccessFlags2::TRANSFER_WRITE,
};
const COPY_FROM: Access = Access {
    layout: vk::ImageLayout::TRANSFER_SRC_OPTIMAL,
    stage: vk::PipelineStageFlags2::COPY,
    access: vk::AccessFlags2::TRANSFER_READ,
};
const SAMPLED: Access = Access {
    layout: vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL,
    stage: vk::PipelineStageFlags2::from_raw(
        vk::PipelineStageFlags2::VERTEX_SHADER.as_raw()
            | vk::PipelineStageFlags2::FRAGMENT_SHADER.as_raw()
            | vk::PipelineStageFlags2::COMPUTE_SHADER.as_raw(),
    ),
    access: vk::AccessFlags2::SHADER_SAMPLED_READ,
};
const STORED: Access = Access {
    layout: vk::ImageLayout::GENERAL,
    stage: vk::PipelineStageFlags2::COMPUTE_SHADER,
    access: vk::AccessFlags2::SHADER_STORAGE_WRITE,
};
const COLOR: Access = Access {
    layout: vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL,
    stage: vk::PipelineStageFlags2::COLOR_ATTACHMENT_OUTPUT,
    access: vk::AccessFlags2::from_raw(
        vk::AccessFlags2::COLOR_ATTACHMENT_READ.as_raw()
            | vk::AccessFlags2::COLOR_ATTACHMENT_WRITE.as_raw(),
    ),
};
const DEPTH: Access = Access {
    layout: vk::ImageLayout::DEPTH_ATTACHMENT_OPTIMAL,
    stage: vk::PipelineStageFlags2::from_raw(
        vk::PipelineStageFlags2::EARLY_FRAGMENT_TESTS.as_raw()
            | vk::PipelineStageFlags2::LATE_FRAGMENT_TESTS.as_raw(),
    ),
    access: vk::AccessFlags2::from_raw(
        vk::AccessFlags2::DEPTH_STENCIL_ATTACHMENT_READ.as_raw()
            | vk::AccessFlags2::DEPTH_STENCIL_ATTACHMENT_WRITE.as_raw(),
    ),
};

struct TextureEntry {
    image: vk::Image,
    /// Everything, for shaders to read.
    view: vk::ImageView,
    /// Each layer of a target, to draw into.
    layers: Vec<vk::ImageView>,
    /// Each mip level of a target that compute shaders write to.
    stores: Vec<vk::ImageView>,
    memory: Allocation,
    size: [u32; 2],
    format: Format,
    last: Access,
    drawn: bool,
}

impl TextureEntry {
    /// Drawn into by passes. Other textures stay readable by shaders after their upload.
    fn target(&self) -> bool {
        !self.layers.is_empty()
    }
}

struct PipelineEntry {
    pipeline: vk::Pipeline,
    point: vk::PipelineBindPoint,
    layout: vk::PipelineLayout,
    groups: Vec<(vk::DescriptorSetLayout, Vec<Slot>)>,
}

struct BindingsEntry {
    pool: vk::DescriptorPool,
    /// One set, or one per frame in flight when a dynamic buffer is bound.
    sets: Vec<vk::DescriptorSet>,
    targets: Vec<Texture>,
    written: Vec<Texture>,
}

enum Garbage {
    Buffer(RawBuffer),
    Texture(TextureEntry),
    Sets(vk::DescriptorPool, Vec<vk::DescriptorSet>),
    Pipeline(PipelineEntry),
}

/// A copy from a staging buffer, recorded ahead of the next submission.
struct Upload {
    source: RawBuffer,
    size: u64,
    to: UploadTarget,
}

enum UploadTarget {
    Buffer(vk::Buffer),
    Texture(vk::Image, Vec<vk::BufferImageCopy>),
}

struct Frame {
    pool: vk::CommandPool,
    commands: vk::CommandBuffer,
    fence: vk::Fence,
    /// Two timestamps for each of `passes`.
    queries: vk::QueryPool,
    passes: Vec<&'static str>,
    submitted: bool,
    /// Where the words of a report go.
    report: Option<RawBuffer>,
    reports: bool,
    garbage: Vec<Garbage>,
}

struct Messenger {
    instance: ext::debug_utils::Instance,
    messenger: vk::DebugUtilsMessengerEXT,
    text: Box<Mutex<Vec<String>>>,
}

pub(super) struct Vulkan {
    adapter: Adapter,
    buffers: Slots<BufferEntry>,
    textures: Slots<TextureEntry>,
    pipelines: Slots<PipelineEntry>,
    bindings: Slots<BindingsEntry>,
    /// By the kind of pipeline, and binding number and kind.
    set_layouts: HashMap<(vk::PipelineBindPoint, Vec<(u32, SlotKind)>), vk::DescriptorSetLayout>,
    /// Whether pipelines with shaders of others can be told to stay within their buffers and images.
    guards: bool,
    /// SPIR-V by shader and entry point.
    code: HashMap<(u64, &'static str), Vec<u32>>,
    descriptor_pools: Vec<vk::DescriptorPool>,
    /// In the order of `Sampler::ALL`.
    samplers: Vec<vk::Sampler>,
    /// Nanoseconds per tick of the graphics card's clock, or 0 if it has none.
    tick: f32,
    timings: Vec<(&'static str, f32)>,
    reported: Option<[u32; REPORT]>,
    uploads: Vec<Upload>,
    /// As many as `FRAMES`.
    frames: Vec<Frame>,
    /// Submissions so far. The next one uses `frames[count % FRAMES]`.
    count: u64,
    queue: vk::Queue,
    presenter: Option<Presenter>,
    /// Empty while a picture is on its way to the screen.
    screens: Slots<Option<ScreenEntry>>,
    // Dropped by hand, before the device it allocates from.
    allocator: ManuallyDrop<Allocator>,
    device: ash::Device,
    messenger: Option<Messenger>,
    instance: ash::Instance,
    entry: ash::Entry,
}

unsafe extern "system" fn collect(
    _: vk::DebugUtilsMessageSeverityFlagsEXT,
    _: vk::DebugUtilsMessageTypeFlagsEXT,
    data: *const vk::DebugUtilsMessengerCallbackDataEXT<'_>,
    user: *mut c_void,
) -> vk::Bool32 {
    // SAFETY: Vulkan passes a valid message, and `user` is the text box, which outlives the
    // messenger.
    unsafe {
        let text = &*user.cast::<Mutex<Vec<String>>>();
        let text_at = |pointer: *const c_char| match pointer.is_null() {
            true => String::new(),
            false => CStr::from_ptr(pointer).to_string_lossy().into_owned(),
        };
        let message =
            format!("{}: {}", text_at((*data).p_message_id_name), text_at((*data).p_message));
        if let Ok(mut text) = text.lock() {
            text.push(message);
        }
    }
    vk::FALSE
}

/// Where the loader is on macOS, which has none of its own: beside the program, or where Homebrew puts it. A program
/// that was started from the desktop does not look there by itself.
#[cfg(target_os = "macos")]
fn load_elsewhere() -> Option<ash::Entry> {
    let beside = std::env::current_exe().ok()?.parent()?.join("libvulkan.1.dylib");
    let brew =
        ["/opt/homebrew/lib", "/usr/local/lib"].map(|folder| format!("{folder}/libvulkan.1.dylib"));
    let places = [beside].into_iter().chain(brew.map(Into::into)).filter(|place| place.is_file());
    // SAFETY: as in `load`.
    places.map(|place| unsafe { ash::Entry::load_from(place) }).find_map(Result::ok)
}

#[cfg(not(target_os = "macos"))]
fn load_elsewhere() -> Option<ash::Entry> {
    None
}

fn load() -> Result<ash::Entry> {
    // SAFETY: the Vulkan loader has no unsound initialisers.
    unsafe { ash::Entry::load() }
        .or_else(|error| load_elsewhere().ok_or(error))
        .map_err(|e| Error::Unsupported(format!("no Vulkan loader: {e}")))
}

fn create_instance(entry: &ash::Entry, validation: bool) -> Result<(ash::Instance, bool)> {
    // SAFETY: plain enumeration and creation with pointers that live through the call.
    unsafe {
        let layers = settled("vkEnumerateInstanceLayerProperties", || {
            entry.enumerate_instance_layer_properties()
        })?;
        let validation =
            validation && layers.iter().any(|l| l.layer_name_as_c_str() == Ok(VALIDATION));
        let available = settled("vkEnumerateInstanceExtensionProperties", || {
            entry.enumerate_instance_extension_properties(None)
        })?;
        let portability = available
            .iter()
            .any(|e| e.extension_name_as_c_str() == Ok(khr::portability_enumeration::NAME));
        let mut extensions = screen::extensions(&available);
        let mut flags = vk::InstanceCreateFlags::empty();
        if portability {
            extensions.push(khr::portability_enumeration::NAME.as_ptr());
            flags |= vk::InstanceCreateFlags::ENUMERATE_PORTABILITY_KHR;
        }
        let mut layers = vec![];
        if validation {
            layers.push(VALIDATION.as_ptr());
            extensions.push(ext::debug_utils::NAME.as_ptr());
            extensions.push(ext::layer_settings::NAME.as_ptr());
        }
        // The layer looks for missing barriers only when it is asked to, and at what shaders read
        // and at load operations only when it is asked for each.
        let on = [vk::TRUE];
        let settings = [
            c"validate_sync",
            c"syncval_shader_accesses_heuristic",
            c"syncval_load_op_after_store_op_validation",
        ]
        .map(|name| {
            let mut setting = vk::LayerSettingEXT::default()
                .layer_name(VALIDATION)
                .setting_name(name)
                .ty(vk::LayerSettingTypeEXT::BOOL32)
                .values(bytemuck::bytes_of(&on));
            // ash counts bytes here, and the layer counts values.
            setting.value_count = on.len() as u32;
            setting
        });
        let mut settings = vk::LayerSettingsCreateInfoEXT::default().settings(&settings);
        let application = vk::ApplicationInfo::default().api_version(vk::API_VERSION_1_3);
        let mut info = vk::InstanceCreateInfo::default()
            .flags(flags)
            .application_info(&application)
            .enabled_layer_names(&layers)
            .enabled_extension_names(&extensions);
        if validation {
            info = info.push_next(&mut settings);
        }
        let created = settled("vkCreateInstance", || match entry.create_instance(&info, None) {
            Err(vk::Result::ERROR_LAYER_NOT_PRESENT) if validation => Ok(None),
            instance => instance.map(Some),
        })?;
        match created {
            Some(instance) => Ok((instance, validation)),
            // The loader lists a layer even if it is built for 64 bits and the program for 32.
            None => create_instance(entry, false),
        }
    }
}

struct Candidate {
    device: vk::PhysicalDevice,
    discrete: bool,
    limits: vk::PhysicalDeviceLimits,
    extensions: Vec<vk::ExtensionProperties>,
    adapter: Adapter,
    /// Single pipelines can be told to stay within their buffers and images.
    guards: bool,
}

impl Candidate {
    fn has(&self, name: &CStr) -> bool {
        self.extensions.iter().any(|e| e.extension_name_as_c_str() == Ok(name))
    }
}

/// Devices with everything the renderer relies on.
fn candidates(instance: &ash::Instance) -> Result<Vec<Candidate>> {
    let mut found = vec![];
    // SAFETY: queries on devices the instance returned.
    unsafe {
        for device in
            settled("vkEnumeratePhysicalDevices", || instance.enumerate_physical_devices())?
        {
            let mut ids = vk::PhysicalDeviceVulkan11Properties::default();
            let mut driver = vk::PhysicalDeviceVulkan12Properties::default();
            let mut properties = vk::PhysicalDeviceProperties2::default();
            let version = instance.get_physical_device_properties(device).api_version;
            if version < vk::API_VERSION_1_3 {
                continue;
            }
            properties = properties.push_next(&mut ids).push_next(&mut driver);
            instance.get_physical_device_properties2(device, &mut properties);
            let properties = properties.properties;
            let mut thirteen = vk::PhysicalDeviceVulkan13Features::default();
            let mut twelve = vk::PhysicalDeviceVulkan12Features::default();
            let mut features = vk::PhysicalDeviceFeatures2::default()
                .push_next(&mut thirteen)
                .push_next(&mut twelve);
            instance.get_physical_device_features2(device, &mut features);
            let features = features.features;
            if thirteen.dynamic_rendering == vk::FALSE
                || thirteen.synchronization2 == vk::FALSE
                || features.sampler_anisotropy == vk::FALSE
                || features.texture_compression_bc == vk::FALSE
                || features.draw_indirect_first_instance == vk::FALSE
            {
                continue;
            }
            let extensions = settled("vkEnumerateDeviceExtensionProperties", || {
                instance.enumerate_device_extension_properties(device)
            })?;
            let mut guards = vk::PhysicalDevicePipelineRobustnessFeaturesEXT::default();
            let mut asked = vk::PhysicalDeviceFeatures2::default().push_next(&mut guards);
            instance.get_physical_device_features2(device, &mut asked);
            let text = |t: Result<&CStr, _>| t.unwrap_or_default().to_string_lossy().into_owned();
            let mut candidate = Candidate {
                device,
                guards: guards.pipeline_robustness == vk::TRUE,
                discrete: properties.device_type == vk::PhysicalDeviceType::DISCRETE_GPU,
                limits: properties.limits,
                extensions,
                adapter: Adapter {
                    api: Api::Vulkan,
                    name: text(properties.device_name_as_c_str()),
                    version: format!(
                        "{}.{}.{}",
                        vk::api_version_major(version),
                        vk::api_version_minor(version),
                        vk::api_version_patch(version)
                    ),
                    driver: format!(
                        "{} {}",
                        text(driver.driver_name_as_c_str()),
                        text(driver.driver_info_as_c_str())
                    ),
                    luid: (ids.device_luid_valid == vk::TRUE)
                        .then(|| u64::from_le_bytes(ids.device_luid)),
                    validation: false,
                    capabilities: Capabilities {
                        draw_indirect_count: twelve.draw_indirect_count == vk::TRUE,
                        ..Default::default()
                    },
                },
            };
            candidate.guards &= candidate.has(ext::pipeline_robustness::NAME);
            candidate.adapter.capabilities.ray_query = candidate.has(khr::ray_query::NAME);
            candidate.adapter.capabilities.mesh_shader = candidate.has(ext::mesh_shader::NAME);
            found.push(candidate);
        }
    }
    Ok(found)
}

pub(super) fn adapters() -> Result<Vec<String>> {
    let entry = load()?;
    let (instance, _) = create_instance(&entry, false)?;
    let names =
        candidates(&instance).map(|found| found.into_iter().map(|c| c.adapter.name).collect());
    // SAFETY: nothing created from the instance is left.
    unsafe { instance.destroy_instance(None) };
    names
}

fn choose(mut found: Vec<Candidate>, choice: &AdapterChoice) -> Result<Candidate> {
    let names: Vec<_> = found.iter().map(|c| c.adapter.name.clone()).collect();
    let index = match choice {
        AdapterChoice::Default => {
            found.iter().position(|c| c.discrete).or((!found.is_empty()).then_some(0))
        }
        AdapterChoice::Named(name) => {
            let name = name.to_lowercase();
            found.iter().position(|c| c.adapter.name.to_lowercase().contains(&name))
        }
        AdapterChoice::Luid(luid) => found.iter().position(|c| c.adapter.luid == Some(*luid)),
        AdapterChoice::Software => {
            return Err(Error::Unsupported("the software adapter is Direct3D 11 only".into()));
        }
    };
    let index = index.ok_or_else(|| {
        Error::Unsupported(format!(
            "no Vulkan 1.3 device matches {choice:?}; suitable devices: {names:?}"
        ))
    })?;
    Ok(found.swap_remove(index))
}

struct Opened {
    /// Whether the queue can write timestamps.
    timed: bool,
    chosen: Candidate,
    device: ash::Device,
    family: u32,
    allocator: Allocator,
}

fn open(instance: &ash::Instance, options: &DeviceOptions) -> Result<Opened> {
    let chosen = choose(candidates(instance)?, &options.adapter)?;
    // SAFETY: the physical device came from the instance, and create infos live through their calls.
    unsafe {
        let families = instance.get_physical_device_queue_family_properties(chosen.device);
        let family = families
            .iter()
            .position(|f| f.queue_flags.contains(vk::QueueFlags::GRAPHICS))
            .ok_or_else(|| Error::Unsupported("the device cannot draw".into()))?
            as u32;
        let timed = families[family as usize].timestamp_valid_bits > 0;
        let queues = [vk::DeviceQueueCreateInfo::default()
            .queue_family_index(family)
            .queue_priorities(&[1.0])];
        let mut extensions = vec![];
        if chosen.has(khr::portability_subset::NAME) {
            extensions.push(khr::portability_subset::NAME.as_ptr());
        }
        if chosen.has(khr::swapchain::NAME) {
            extensions.push(khr::swapchain::NAME.as_ptr());
        }
        if chosen.guards {
            extensions.push(ext::pipeline_robustness::NAME.as_ptr());
        }
        let mut guards = vk::PhysicalDevicePipelineRobustnessFeaturesEXT::default()
            .pipeline_robustness(chosen.guards);
        let features = vk::PhysicalDeviceFeatures::default()
            .sampler_anisotropy(true)
            .texture_compression_bc(true)
            .draw_indirect_first_instance(true)
            .shader_storage_image_extended_formats(true);
        let mut thirteen = vk::PhysicalDeviceVulkan13Features::default()
            .dynamic_rendering(true)
            .synchronization2(true);
        let info = vk::DeviceCreateInfo::default()
            .queue_create_infos(&queues)
            .enabled_extension_names(&extensions)
            .enabled_features(&features)
            .push_next(&mut thirteen);
        let info = if chosen.guards { info.push_next(&mut guards) } else { info };
        let device =
            instance.create_device(chosen.device, &info, None).map_err(failed("vkCreateDevice"))?;
        let allocator = Allocator::new(&AllocatorCreateDesc {
            instance: instance.clone(),
            device: device.clone(),
            physical_device: chosen.device,
            debug_settings: Default::default(),
            buffer_device_address: false,
            allocation_sizes: Default::default(),
        });
        match allocator {
            Ok(allocator) => Ok(Opened { timed, chosen, device, family, allocator }),
            Err(e) => {
                device.destroy_device(None);
                Err(e.into())
            }
        }
    }
}

fn format(format: Format) -> vk::Format {
    match format {
        Format::R8 => vk::Format::R8_UNORM,
        Format::Rg8 => vk::Format::R8G8_UNORM,
        Format::Rgba8 => vk::Format::R8G8B8A8_UNORM,
        Format::Rgba8Srgb => vk::Format::R8G8B8A8_SRGB,
        Format::Bgra8 => vk::Format::B8G8R8A8_UNORM,
        Format::Rgb10a2 => vk::Format::A2B10G10R10_UNORM_PACK32,
        Format::Rg11b10Float => vk::Format::B10G11R11_UFLOAT_PACK32,
        Format::R16Float => vk::Format::R16_SFLOAT,
        Format::Rg16Float => vk::Format::R16G16_SFLOAT,
        Format::Rgba16Float => vk::Format::R16G16B16A16_SFLOAT,
        Format::R32Float => vk::Format::R32_SFLOAT,
        Format::Depth32Float => vk::Format::D32_SFLOAT,
        Format::Bc1 => vk::Format::BC1_RGBA_UNORM_BLOCK,
        Format::Bc1Srgb => vk::Format::BC1_RGBA_SRGB_BLOCK,
        Format::Bc2 => vk::Format::BC2_UNORM_BLOCK,
        Format::Bc2Srgb => vk::Format::BC2_SRGB_BLOCK,
        Format::Bc3 => vk::Format::BC3_UNORM_BLOCK,
        Format::Bc3Srgb => vk::Format::BC3_SRGB_BLOCK,
        Format::Bc5 => vk::Format::BC5_UNORM_BLOCK,
        Format::Bc7 => vk::Format::BC7_UNORM_BLOCK,
        Format::Bc7Srgb => vk::Format::BC7_SRGB_BLOCK,
    }
}

fn vertex_format(format: VertexFormat) -> vk::Format {
    match format {
        VertexFormat::Float2 => vk::Format::R32G32_SFLOAT,
        VertexFormat::Float3 => vk::Format::R32G32B32_SFLOAT,
        VertexFormat::Float4 => vk::Format::R32G32B32A32_SFLOAT,
        VertexFormat::Unorm8x4 => vk::Format::R8G8B8A8_UNORM,
        VertexFormat::Uint16x4 => vk::Format::R16G16B16A16_UINT,
        VertexFormat::Unorm16x4 => vk::Format::R16G16B16A16_UNORM,
        VertexFormat::Uint => vk::Format::R32_UINT,
    }
}

fn aspect(format: Format) -> vk::ImageAspectFlags {
    match format {
        Format::Depth32Float => vk::ImageAspectFlags::DEPTH,
        _ => vk::ImageAspectFlags::COLOR,
    }
}

/// Has the card check what shaders read and write, for those that others wrote.
fn guard() -> vk::PipelineRobustnessCreateInfoEXT<'static> {
    let buffers = vk::PipelineRobustnessBufferBehaviorEXT::ROBUST_BUFFER_ACCESS;
    vk::PipelineRobustnessCreateInfoEXT::default()
        .storage_buffers(buffers)
        .uniform_buffers(buffers)
        .images(vk::PipelineRobustnessImageBehaviorEXT::ROBUST_IMAGE_ACCESS)
}

fn descriptor_type(kind: SlotKind) -> vk::DescriptorType {
    match kind {
        SlotKind::Uniform => vk::DescriptorType::UNIFORM_BUFFER,
        SlotKind::Storage | SlotKind::Work => vk::DescriptorType::STORAGE_BUFFER,
        SlotKind::Texture => vk::DescriptorType::SAMPLED_IMAGE,
        SlotKind::Image => vk::DescriptorType::STORAGE_IMAGE,
        SlotKind::Sampler => vk::DescriptorType::SAMPLER,
    }
}

fn missing(what: &str) -> Error {
    Error::Invalid(format!("{what} does not exist"))
}

impl Vulkan {
    pub fn new(options: &DeviceOptions) -> Result<Self> {
        let entry = load()?;
        let (instance, validation) = create_instance(&entry, options.validation)?;
        let opened = open(&instance, options);
        let Opened { timed, chosen, device, family, allocator } = match opened {
            Ok(opened) => opened,
            Err(e) => {
                // SAFETY: `open` leaves nothing behind when it fails.
                unsafe { instance.destroy_instance(None) };
                return Err(e);
            }
        };
        // SAFETY: the family came from this physical device, and has at least one queue.
        let queue = unsafe { device.get_device_queue(family, 0) };
        let presents = screen::supported(&entry) && chosen.has(khr::swapchain::NAME);
        let presenter = presents.then(|| Presenter {
            physical: chosen.device,
            family,
            surfaces: khr::surface::Instance::new(&entry, &instance),
            swapchains: khr::swapchain::Device::new(&instance, &device),
        });
        let mut vulkan = Self {
            adapter: Adapter { validation, ..chosen.adapter },
            guards: chosen.guards,
            buffers: Slots::default(),
            textures: Slots::default(),
            pipelines: Slots::default(),
            bindings: Slots::default(),
            set_layouts: HashMap::new(),
            descriptor_pools: vec![],
            code: HashMap::new(),
            samplers: vec![],
            tick: 0.0,
            timings: vec![],
            reported: None,
            uploads: vec![],
            frames: vec![],
            count: 0,
            queue,
            presenter,
            screens: Slots::default(),
            allocator: ManuallyDrop::new(allocator),
            device,
            messenger: None,
            instance,
            entry,
        };
        if timed {
            vulkan.tick = chosen.limits.timestamp_period;
        }
        // From here on, dropping `vulkan` cleans up whatever has been made.
        vulkan.prepare(family, &chosen.limits, options.anisotropy)?;
        Ok(vulkan)
    }

    fn prepare(
        &mut self,
        family: u32,
        limits: &vk::PhysicalDeviceLimits,
        anisotropy: u8,
    ) -> Result<()> {
        // SAFETY: the device is alive, and create infos live through their calls.
        unsafe {
            for _ in 0..FRAMES {
                let info = vk::CommandPoolCreateInfo::default().queue_family_index(family);
                let pool = self.device.create_command_pool(&info, None)?;
                self.frames.push(Frame {
                    pool,
                    commands: vk::CommandBuffer::null(),
                    fence: vk::Fence::null(),
                    queries: vk::QueryPool::null(),
                    passes: vec![],
                    submitted: false,
                    report: None,
                    reports: false,
                    garbage: vec![],
                });
            }
            for index in 0..FRAMES {
                let usage = vk::BufferUsageFlags::TRANSFER_DST;
                let size = (REPORT * 4) as u64;
                let report = self.raw_buffer(size, usage, MemoryLocation::GpuToCpu)?;
                self.frames[index].report = Some(report);
            }
            for frame in &mut self.frames {
                let info = vk::CommandBufferAllocateInfo::default()
                    .command_pool(frame.pool)
                    .command_buffer_count(1);
                frame.commands = self.device.allocate_command_buffers(&info)?[0];
                frame.fence = self.device.create_fence(&vk::FenceCreateInfo::default(), None)?;
                if self.tick > 0.0 {
                    let info = vk::QueryPoolCreateInfo::default()
                        .query_type(vk::QueryType::TIMESTAMP)
                        .query_count(2 * MAX_SPANS as u32);
                    frame.queries = self.device.create_query_pool(&info, None)?;
                }
            }
            let anisotropy = limits.max_sampler_anisotropy.min(f32::from(anisotropy)).max(1.0);
            let held = vk::SamplerAddressMode::CLAMP_TO_EDGE;
            let bilinear = vk::SamplerCreateInfo::default()
                .mag_filter(vk::Filter::LINEAR)
                .min_filter(vk::Filter::LINEAR)
                .address_mode_v(held);
            for sampler in Sampler::ALL {
                let info = match sampler {
                    Sampler::Surface => bilinear
                        .mipmap_mode(vk::SamplerMipmapMode::LINEAR)
                        .address_mode_v(vk::SamplerAddressMode::REPEAT)
                        .anisotropy_enable(anisotropy > 1.0)
                        .max_anisotropy(anisotropy)
                        .max_lod(vk::LOD_CLAMP_NONE),
                    Sampler::Image => bilinear.address_mode_u(held),
                    Sampler::Level => bilinear
                        .address_mode_u(held)
                        .mipmap_mode(vk::SamplerMipmapMode::LINEAR)
                        .max_lod(vk::LOD_CLAMP_NONE),
                    Sampler::Panorama => bilinear,
                    Sampler::Shadow => bilinear
                        .address_mode_u(held)
                        .compare_enable(true)
                        .compare_op(vk::CompareOp::GREATER_OR_EQUAL),
                };
                self.samplers.push(self.device.create_sampler(&info, None)?);
            }
            if self.adapter.validation {
                use vk::{
                    DebugUtilsMessageSeverityFlagsEXT as Severity,
                    DebugUtilsMessageTypeFlagsEXT as Type,
                };
                let text = Box::new(Mutex::new(vec![]));
                let debug = ext::debug_utils::Instance::new(&self.entry, &self.instance);
                let info = vk::DebugUtilsMessengerCreateInfoEXT::default()
                    .message_severity(Severity::WARNING | Severity::ERROR)
                    .message_type(Type::GENERAL | Type::VALIDATION)
                    .pfn_user_callback(Some(collect))
                    .user_data((&raw const *text).cast_mut().cast());
                let messenger = debug.create_debug_utils_messenger(&info, None)?;
                self.messenger = Some(Messenger { instance: debug, messenger, text });
            }
        }
        Ok(())
    }

    fn slot(&self) -> usize {
        (self.count % FRAMES as u64) as usize
    }

    /// Frees something the latest submission may still use, once it has finished.
    fn retire(&mut self, garbage: Garbage) {
        let last = (self.count.saturating_sub(1) % FRAMES as u64) as usize;
        self.frames[last].garbage.push(garbage);
    }

    fn free(&mut self, garbage: Garbage) {
        // SAFETY: callers pass resources that no pending submission uses.
        unsafe {
            match garbage {
                Garbage::Buffer(raw) => self.free_buffer(raw),
                Garbage::Pipeline(entry) => {
                    self.device.destroy_pipeline(entry.pipeline, None);
                    self.device.destroy_pipeline_layout(entry.layout, None);
                }
                Garbage::Texture(t) => {
                    for view in t.layers.into_iter().chain(t.stores).chain([t.view]) {
                        self.device.destroy_image_view(view, None);
                    }
                    self.device.destroy_image(t.image, None);
                    // The block goes back to the allocator; there is nothing to report.
                    let _ = self.allocator.free(t.memory);
                }
                Garbage::Sets(pool, sets) => {
                    let _ = self.device.free_descriptor_sets(pool, &sets);
                }
            }
        }
    }

    unsafe fn free_buffer(&mut self, raw: RawBuffer) {
        // SAFETY: as for `free`.
        unsafe { self.device.destroy_buffer(raw.buffer, None) };
        let _ = self.allocator.free(raw.memory);
    }

    fn raw_buffer(
        &mut self,
        size: u64,
        usage: vk::BufferUsageFlags,
        location: MemoryLocation,
    ) -> Result<RawBuffer> {
        // SAFETY: the memory fits the buffer's own requirements.
        unsafe {
            let info = vk::BufferCreateInfo::default().size(size).usage(usage);
            let buffer = self.device.create_buffer(&info, None)?;
            let memory = self.allocator.allocate(&AllocationCreateDesc {
                name: "buffer",
                requirements: self.device.get_buffer_memory_requirements(buffer),
                location,
                linear: true,
                allocation_scheme: AllocationScheme::GpuAllocatorManaged,
            });
            let memory = match memory {
                Ok(memory) => memory,
                Err(e) => {
                    self.device.destroy_buffer(buffer, None);
                    return Err(e.into());
                }
            };
            self.device.bind_buffer_memory(buffer, memory.memory(), memory.offset())?;
            Ok(RawBuffer { buffer, memory })
        }
    }

    fn staging<'a>(
        &mut self,
        parts: impl Iterator<Item = &'a [u8]> + Clone,
    ) -> Result<(RawBuffer, u64)> {
        let size: usize = parts.clone().map(<[u8]>::len).sum();
        let mut raw = self.raw_buffer(
            size as u64,
            vk::BufferUsageFlags::TRANSFER_SRC,
            MemoryLocation::CpuToGpu,
        )?;
        let mut at = 0;
        for part in parts {
            fill(&mut raw, at, part)?;
            at += part.len();
        }
        Ok((raw, size as u64))
    }

    /// A view of a mip level of one layer, or of everything as an array or a single image.
    fn create_view(
        &self,
        image: vk::Image,
        desc: &TextureDesc,
        part: Option<(u32, u32)>,
    ) -> Result<vk::ImageView> {
        let mut range = whole(aspect(desc.format));
        if let Some((layer, mip)) = part {
            range = range.base_array_layer(layer).layer_count(1).base_mip_level(mip).level_count(1);
        }
        let info = vk::ImageViewCreateInfo::default()
            .image(image)
            .view_type(if part.is_none() && desc.layers.is_some() {
                vk::ImageViewType::TYPE_2D_ARRAY
            } else {
                vk::ImageViewType::TYPE_2D
            })
            .format(format(desc.format))
            .subresource_range(range);
        // SAFETY: the image is alive and has memory.
        Ok(unsafe { self.device.create_image_view(&info, None)? })
    }

    fn set_layout(
        &mut self,
        point: vk::PipelineBindPoint,
        slots: &[Slot],
    ) -> Result<vk::DescriptorSetLayout> {
        let key = (point, slots.iter().map(|slot| (slot.binding, slot.kind)).collect());
        if let Some(&layout) = self.set_layouts.get(&key) {
            return Ok(layout);
        }
        let stages = match point {
            vk::PipelineBindPoint::COMPUTE => vk::ShaderStageFlags::COMPUTE,
            _ => vk::ShaderStageFlags::VERTEX | vk::ShaderStageFlags::FRAGMENT,
        };
        let bindings: Vec<_> = slots
            .iter()
            .map(|slot| {
                vk::DescriptorSetLayoutBinding::default()
                    .binding(slot.binding)
                    .descriptor_type(descriptor_type(slot.kind))
                    .descriptor_count(1)
                    .stage_flags(stages)
            })
            .collect();
        let info = vk::DescriptorSetLayoutCreateInfo::default().bindings(&bindings);
        // SAFETY: the bindings live through the call.
        let layout = unsafe { self.device.create_descriptor_set_layout(&info, None)? };
        self.set_layouts.insert(key, layout);
        Ok(layout)
    }

    fn code(
        &mut self,
        shader: &Shader,
        stage: ShaderStage,
        entry: &'static str,
    ) -> Result<Vec<u32>> {
        // Two versions of what an author wrote have the same name.
        if shader.foreign {
            return shader.spirv(stage, entry);
        }
        let key = (shader.mark, entry);
        if let Some(code) = self.code.get(&key) {
            return Ok(code.clone());
        }
        let code = shader.spirv(stage, entry)?;
        self.code.insert(key, code.clone());
        Ok(code)
    }

    fn allocate_sets(
        &mut self,
        layout: vk::DescriptorSetLayout,
        count: usize,
    ) -> Result<(vk::DescriptorPool, Vec<vk::DescriptorSet>)> {
        let layouts = vec![layout; count];
        // SAFETY: pools and layouts are alive.
        unsafe {
            if let Some(&pool) = self.descriptor_pools.last() {
                let info = vk::DescriptorSetAllocateInfo::default()
                    .descriptor_pool(pool)
                    .set_layouts(&layouts);
                match self.device.allocate_descriptor_sets(&info) {
                    Ok(sets) => return Ok((pool, sets)),
                    Err(
                        vk::Result::ERROR_OUT_OF_POOL_MEMORY | vk::Result::ERROR_FRAGMENTED_POOL,
                    ) => {}
                    Err(e) => return Err(e.into()),
                }
            }
            const SETS: u32 = 256;
            let sizes = [
                SlotKind::Uniform,
                SlotKind::Storage,
                SlotKind::Texture,
                SlotKind::Image,
                SlotKind::Sampler,
            ]
            .map(|kind| {
                vk::DescriptorPoolSize::default()
                    .ty(descriptor_type(kind))
                    .descriptor_count(SETS * 4)
            });
            let pool = self.device.create_descriptor_pool(
                &vk::DescriptorPoolCreateInfo::default()
                    .flags(vk::DescriptorPoolCreateFlags::FREE_DESCRIPTOR_SET)
                    .max_sets(SETS)
                    .pool_sizes(&sizes),
                None,
            )?;
            self.descriptor_pools.push(pool);
            let info = vk::DescriptorSetAllocateInfo::default()
                .descriptor_pool(pool)
                .set_layouts(&layouts);
            Ok((pool, self.device.allocate_descriptor_sets(&info)?))
        }
    }

    fn transition(&mut self, texture: Texture, next: Access, keep: bool) -> Result<()> {
        let commands = self.frames[self.slot()].commands;
        let entry = self.textures.get_mut(texture.0).ok_or_else(|| missing("texture"))?;
        let mut barrier = image_barrier(entry.image, aspect(entry.format), entry.last, next);
        // Layers of an array are drawn one at a time, so the others have something to lose.
        if !keep && entry.layers.len() == 1 {
            barrier.old_layout = vk::ImageLayout::UNDEFINED;
        }
        // Reads after the same kind of read need no barrier.
        if entry.last != next || next != SAMPLED {
            entry.last = next;
            // SAFETY: the command buffer is recording and the image is alive.
            unsafe {
                self.device.cmd_pipeline_barrier2(
                    commands,
                    &vk::DependencyInfo::default().image_memory_barriers(&[barrier]),
                );
            }
        }
        Ok(())
    }

    fn record_uploads(&mut self) {
        let slot = self.slot();
        let commands = self.frames[slot].commands;
        let uploads = std::mem::take(&mut self.uploads);
        if uploads.iter().any(|upload| matches!(upload.to, UploadTarget::Buffer(_))) {
            // The frame before may still read what is replaced here.
            use vk::{AccessFlags2 as Access, PipelineStageFlags2 as Stage};
            let readers = Stage::VERTEX_INPUT
                | Stage::VERTEX_SHADER
                | Stage::FRAGMENT_SHADER
                | Stage::COMPUTE_SHADER
                | Stage::COPY;
            self.barrier([readers, Stage::COPY], [Access::TRANSFER_WRITE, Access::TRANSFER_WRITE]);
        }
        for upload in uploads {
            // SAFETY: source and destination stay alive until this submission has finished, and
            // the regions were computed from the texture's own size.
            unsafe {
                match upload.to {
                    UploadTarget::Buffer(buffer) => {
                        let region = vk::BufferCopy::default().size(upload.size);
                        self.device.cmd_copy_buffer(
                            commands,
                            upload.source.buffer,
                            buffer,
                            &[region],
                        );
                    }
                    UploadTarget::Texture(image, regions) => {
                        let color = vk::ImageAspectFlags::COLOR;
                        let barrier = |from, to| [image_barrier(image, color, from, to)];
                        self.device.cmd_pipeline_barrier2(
                            commands,
                            &vk::DependencyInfo::default()
                                .image_memory_barriers(&barrier(UNUSED, COPY_TO)),
                        );
                        self.device.cmd_copy_buffer_to_image(
                            commands,
                            upload.source.buffer,
                            image,
                            COPY_TO.layout,
                            &regions,
                        );
                        self.device.cmd_pipeline_barrier2(
                            commands,
                            &vk::DependencyInfo::default()
                                .image_memory_barriers(&barrier(COPY_TO, SAMPLED)),
                        );
                    }
                }
            }
            self.frames[slot].garbage.push(Garbage::Buffer(upload.source));
        }
        let written = vk::MemoryBarrier2::default()
            .src_stage_mask(vk::PipelineStageFlags2::COPY)
            .src_access_mask(vk::AccessFlags2::TRANSFER_WRITE)
            .dst_stage_mask(
                vk::PipelineStageFlags2::VERTEX_INPUT
                    | vk::PipelineStageFlags2::VERTEX_SHADER
                    | vk::PipelineStageFlags2::FRAGMENT_SHADER
                    | vk::PipelineStageFlags2::COMPUTE_SHADER,
            )
            .dst_access_mask(vk::AccessFlags2::MEMORY_READ);
        // SAFETY: the command buffer is recording.
        unsafe {
            self.device.cmd_pipeline_barrier2(
                commands,
                &vk::DependencyInfo::default().memory_barriers(&[written]),
            );
        }
    }

    /// `span` says whether the time of a span starts with the pass, and whether it ends.
    fn record_pass(&mut self, pass: &Pass, span: [bool; 2]) -> Result<()> {
        check_pass(pass, self)?;
        let slot = self.slot();
        let commands = self.frames[slot].commands;
        for bindings in bindings_of(pass) {
            for texture in self.bound(bindings).to_vec() {
                self.transition(texture, SAMPLED, true)?;
            }
        }
        for color in &pass.colors {
            self.transition(color.texture, COLOR, color.clear.is_none())?;
        }
        if let Some(depth) = &pass.depth {
            self.transition(depth.texture, DEPTH, depth.clear.is_none())?;
        }
        let load = |cleared: bool| match cleared {
            true => vk::AttachmentLoadOp::CLEAR,
            false => vk::AttachmentLoadOp::LOAD,
        };
        let mut size = None;
        let mut view = |texture: Texture, layer: u32| {
            let entry = self.textures.get(texture.0).ok_or_else(|| missing("target"))?;
            if *size.get_or_insert(entry.size) != entry.size {
                return Err(Error::Invalid(format!("attachments of {} differ in size", pass.name)));
            }
            entry.layers.get(layer as usize).copied().ok_or_else(|| missing("layer"))
        };
        let mut colors = vec![];
        for color in &pass.colors {
            colors.push(
                vk::RenderingAttachmentInfo::default()
                    .image_view(view(color.texture, color.layer)?)
                    .image_layout(COLOR.layout)
                    .load_op(load(color.clear.is_some()))
                    .store_op(vk::AttachmentStoreOp::STORE)
                    .clear_value(vk::ClearValue {
                        color: vk::ClearColorValue { float32: color.clear.unwrap_or_default() },
                    }),
            );
        }
        let mut info = vk::RenderingInfo::default().layer_count(1).color_attachments(&colors);
        let attached;
        if let Some(depth) = &pass.depth {
            attached = vk::RenderingAttachmentInfo::default()
                .image_view(view(depth.texture, depth.layer)?)
                .image_layout(DEPTH.layout)
                .load_op(load(depth.clear.is_some()))
                .store_op(vk::AttachmentStoreOp::STORE)
                .clear_value(vk::ClearValue {
                    depth_stencil: vk::ClearDepthStencilValue {
                        depth: depth.clear.unwrap_or_default(),
                        stencil: 0,
                    },
                });
            info = info.depth_attachment(&attached);
        }
        let [width, height] = size.ok_or_else(|| missing("attachment"))?;
        let area = vk::Rect2D::default().extent(vk::Extent2D { width, height });
        info = info.render_area(area);
        // Height is negative so that clip space has Y up, as in Direct3D.
        let viewport = vk::Viewport {
            x: 0.0,
            y: height as f32,
            width: width as f32,
            height: -(height as f32),
            min_depth: 0.0,
            max_depth: 1.0,
        };
        if span[0] {
            self.stamp(pass.name);
        }
        // SAFETY: attachments are in the layouts named above, and `draw` checks its handles.
        let result = unsafe {
            self.device.cmd_begin_rendering(commands, &info);
            self.device.cmd_set_viewport(commands, 0, &[viewport]);
            self.device.cmd_set_scissor(commands, 0, &[area]);
            let mut last = None;
            let mut result = Ok(());
            for draw in pass.draws {
                result = self.draw(commands, slot, last, draw);
                if result.is_err() {
                    break;
                }
                last = Some(draw);
            }
            self.device.cmd_end_rendering(commands);
            result
        };
        if span[1] {
            self.stamp("");
        }
        for texture in
            pass.colors.iter().map(|c| c.texture).chain(pass.depth.iter().map(|d| d.texture))
        {
            if let Some(entry) = self.textures.get_mut(texture.0) {
                entry.drawn = true;
            }
        }
        result
    }

    fn record_compute(
        &mut self,
        name: &'static str,
        dispatches: &[Dispatch],
        span: [bool; 2],
    ) -> Result<()> {
        use vk::{AccessFlags2 as Access, PipelineStageFlags2 as Stage};
        check_dispatches(name, dispatches, self)?;
        let slot = self.slot();
        let commands = self.frames[slot].commands;
        for dispatch in dispatches {
            for texture in self.bound(dispatch.bindings).to_vec() {
                self.transition(texture, SAMPLED, true)?;
            }
            for texture in self.written(dispatch.bindings).to_vec() {
                self.transition(texture, STORED, true)?;
                if let Some(entry) = self.textures.get_mut(texture.0) {
                    entry.drawn = true;
                }
            }
        }
        if span[0] {
            self.stamp(name);
        }
        let used = Access::SHADER_STORAGE_READ | Access::SHADER_STORAGE_WRITE;
        // Whoever draws may read it in the shaders, as vertices, or as the numbers of a call.
        let readers = Stage::VERTEX_INPUT
            | Stage::VERTEX_SHADER
            | Stage::FRAGMENT_SHADER
            | Stage::DRAW_INDIRECT
            | Stage::COPY;
        // The frame before may still draw with what is written here.
        let mut from = readers;
        for dispatch in dispatches {
            let entry = self.pipelines.get(dispatch.pipeline.0);
            let entry = entry.ok_or_else(|| missing("pipeline"))?;
            let bindings = self.bindings.get(dispatch.bindings.0);
            let sets = &bindings.ok_or_else(|| missing("bindings"))?.sets;
            self.barrier(
                [from | Stage::COMPUTE_SHADER, Stage::COMPUTE_SHADER],
                [Access::SHADER_STORAGE_WRITE, used],
            );
            from = Stage::COMPUTE_SHADER;
            let [across, down] = dispatch.groups;
            // SAFETY: the command buffer is outside of a rendering scope, and every handle was
            // looked up. The shaders stay within their buffers.
            unsafe {
                self.device.cmd_bind_pipeline(commands, entry.point, entry.pipeline);
                self.device.cmd_bind_descriptor_sets(
                    commands,
                    entry.point,
                    entry.layout,
                    0,
                    &[sets[slot % sets.len()]],
                    &[],
                );
                self.device.cmd_dispatch(commands, across, down, 1);
            }
        }
        self.barrier(
            [Stage::COMPUTE_SHADER, readers],
            [
                Access::SHADER_STORAGE_WRITE,
                Access::SHADER_STORAGE_READ
                    | Access::VERTEX_ATTRIBUTE_READ
                    | Access::INDIRECT_COMMAND_READ
                    | Access::TRANSFER_READ,
            ],
        );
        if span[1] {
            self.stamp("");
        }
        Ok(())
    }

    /// Makes the second stages wait for the first, and see what they wrote.
    fn barrier(&self, stages: [vk::PipelineStageFlags2; 2], access: [vk::AccessFlags2; 2]) {
        let barrier = [vk::MemoryBarrier2::default()
            .src_stage_mask(stages[0])
            .dst_stage_mask(stages[1])
            .src_access_mask(access[0])
            .dst_access_mask(access[1])];
        let commands = self.frames[self.slot()].commands;
        let info = vk::DependencyInfo::default().memory_barriers(&barrier);
        // SAFETY: the command buffer is recording.
        unsafe { self.device.cmd_pipeline_barrier2(commands, &info) };
    }

    /// Copies the words of a report to where the processor can read them.
    fn record_report(&mut self, report: Buffer) -> Result<()> {
        let slot = self.slot();
        let from = self.buffers.get(report.0).ok_or_else(|| missing("buffer"))?.copies[0].buffer;
        let to = self.frames[slot].report.as_ref().ok_or_else(|| missing("report"))?.buffer;
        let region = [vk::BufferCopy::default().size((REPORT * 4) as u64)];
        // SAFETY: both buffers are alive and hold at least a report.
        unsafe { self.device.cmd_copy_buffer(self.frames[slot].commands, from, to, &region) };
        self.barrier(
            [vk::PipelineStageFlags2::COPY, vk::PipelineStageFlags2::HOST],
            [vk::AccessFlags2::TRANSFER_WRITE, vk::AccessFlags2::HOST_READ],
        );
        self.frames[slot].reports = true;
        Ok(())
    }

    /// Records the time before a span, or after it without a name.
    fn stamp(&mut self, name: &'static str) {
        let slot = self.slot();
        let frame = &mut self.frames[slot];
        if self.tick == 0.0 {
            return;
        }
        let end = name.is_empty();
        if !end {
            frame.passes.push(name);
        }
        let pass = frame.passes.len() - 1;
        if pass >= MAX_SPANS {
            return;
        }
        let query = 2 * pass as u32 + u32::from(end);
        // SAFETY: the pool has two queries for each of `MAX_SPANS`, reset at the start.
        unsafe {
            self.device.cmd_write_timestamp2(
                frame.commands,
                vk::PipelineStageFlags2::ALL_COMMANDS,
                frame.queries,
                query,
            );
        }
    }

    /// Reads the report and the timestamps of a frame that has finished.
    fn collect(&mut self, slot: usize) -> Result<()> {
        let frame = &self.frames[slot];
        if frame.reports {
            let mapped = frame.report.as_ref().and_then(|raw| raw.memory.mapped_slice());
            let words = mapped.and_then(|bytes| bytes.as_chunks().0.get(..REPORT));
            self.reported = words.map(|w| std::array::from_fn(|i| u32::from_ne_bytes(w[i])));
        } else if !frame.passes.is_empty() {
            self.reported = None;
        }
        // The submission that reads a picture has no passes, and says nothing about a frame.
        if frame.passes.is_empty() {
            return Ok(());
        }
        let mut ticks = vec![0u64; 2 * frame.passes.len().min(MAX_SPANS)];
        // SAFETY: every query was written by a submission that has finished.
        unsafe {
            let flags = vk::QueryResultFlags::TYPE_64;
            self.device.get_query_pool_results(frame.queries, 0, &mut ticks, flags)?;
        }
        let spans = ticks.as_chunks::<2>().0.iter();
        let spans = spans.map(|[from, to]| to.wrapping_sub(*from) as f32 * self.tick / 1e6);
        self.timings = frame.passes.iter().copied().zip(spans).collect();
        Ok(())
    }

    /// Records a draw, setting only what differs from the one before it.
    unsafe fn draw(
        &self,
        commands: vk::CommandBuffer,
        slot: usize,
        last: Option<&DrawCall>,
        draw: &DrawCall,
    ) -> Result<()> {
        let device = &self.device;
        let pipeline = self.pipelines.get(draw.pipeline.0).ok_or_else(|| missing("pipeline"))?;
        let buffer = |handle: Buffer| {
            let entry = self.buffers.get(handle.0).ok_or_else(|| missing("buffer"))?;
            Ok::<_, Error>(entry.copies[entry.latest].buffer)
        };
        // SAFETY: the command buffer is inside a rendering scope, every handle was looked up, and
        // the caller keeps counts within the buffers.
        unsafe {
            let same_pipeline = last.is_some_and(|l| l.pipeline == draw.pipeline);
            if !same_pipeline {
                device.cmd_bind_pipeline(
                    commands,
                    vk::PipelineBindPoint::GRAPHICS,
                    pipeline.pipeline,
                );
            }
            for (group, bindings) in draw.bindings.iter().enumerate() {
                let Some(bindings) = bindings else { continue };
                if same_pipeline && last.is_some_and(|l| l.bindings[group] == Some(*bindings)) {
                    continue;
                }
                let entry = self.bindings.get(bindings.0).ok_or_else(|| missing("bindings"))?;
                device.cmd_bind_descriptor_sets(
                    commands,
                    vk::PipelineBindPoint::GRAPHICS,
                    pipeline.layout,
                    group as u32,
                    &[entry.sets[slot % entry.sets.len()]],
                    &[],
                );
            }
            for (binding, stream) in draw.streams.iter().enumerate() {
                let Some(stream) = stream else { continue };
                if last.is_some_and(|l| l.streams[binding] == Some(*stream)) {
                    continue;
                }
                device.cmd_bind_vertex_buffers(commands, binding as u32, &[buffer(*stream)?], &[0]);
            }
            let Some((indices, wide)) = draw.indices else {
                device.cmd_draw(commands, draw.count, draw.instances, 0, draw.first_instance);
                return Ok(());
            };
            if last.is_none_or(|l| l.indices != draw.indices) {
                let kind = if wide { vk::IndexType::UINT32 } else { vk::IndexType::UINT16 };
                device.cmd_bind_index_buffer(commands, buffer(indices)?, 0, kind);
            }
            if let Some((arguments, place)) = draw.arguments {
                let place = u64::from(place);
                device.cmd_draw_indexed_indirect(commands, buffer(arguments)?, place, 1, 0);
                return Ok(());
            }
            device.cmd_draw_indexed(
                commands,
                draw.count,
                draw.instances,
                0,
                0,
                draw.first_instance,
            );
        }
        Ok(())
    }

    /// Runs `record` between the start of a command buffer and its submission.
    fn run(&mut self, record: impl FnOnce(&mut Self) -> Result<()>) -> Result<()> {
        let slot = self.slot();
        let commands = self.frames[slot].commands;
        // SAFETY: `begin` made sure that the frame's pool and fence are idle.
        unsafe {
            self.device
                .reset_command_pool(self.frames[slot].pool, vk::CommandPoolResetFlags::empty())?;
            self.device.begin_command_buffer(
                commands,
                &vk::CommandBufferBeginInfo::default()
                    .flags(vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT),
            )?;
            if self.tick > 0.0 {
                let queries = self.frames[slot].queries;
                self.device.cmd_reset_query_pool(commands, queries, 0, 2 * MAX_SPANS as u32);
            }
            self.frames[slot].passes.clear();
            self.frames[slot].reports = false;
            self.record_uploads();
            record(self)?;
            self.device.end_command_buffer(commands)?;
            let buffers = [vk::CommandBufferSubmitInfo::default().command_buffer(commands)];
            let submit = vk::SubmitInfo2::default().command_buffer_infos(&buffers);
            let frame = &mut self.frames[slot];
            self.device.queue_submit2(self.queue, &[submit], frame.fence)?;
            frame.submitted = true;
        }
        self.count += 1;
        Ok(())
    }
}

fn whole(aspect: vk::ImageAspectFlags) -> vk::ImageSubresourceRange {
    vk::ImageSubresourceRange::default()
        .aspect_mask(aspect)
        .level_count(vk::REMAINING_MIP_LEVELS)
        .layer_count(vk::REMAINING_ARRAY_LAYERS)
}

fn image_barrier(
    image: vk::Image,
    aspect: vk::ImageAspectFlags,
    from: Access,
    to: Access,
) -> vk::ImageMemoryBarrier2<'static> {
    vk::ImageMemoryBarrier2::default()
        .src_stage_mask(from.stage)
        .src_access_mask(from.access)
        .dst_stage_mask(to.stage)
        .dst_access_mask(to.access)
        .old_layout(from.layout)
        .new_layout(to.layout)
        .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
        .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
        .image(image)
        .subresource_range(whole(aspect))
}

fn fill(raw: &mut RawBuffer, at: usize, data: &[u8]) -> Result<()> {
    let mapped = raw
        .memory
        .mapped_slice_mut()
        .and_then(|m| m.get_mut(at..at + data.len()))
        .ok_or_else(|| Error::Device("Vulkan memory: buffer is not mapped".into()))?;
    mapped.copy_from_slice(data);
    Ok(())
}

/// An entry point's name as Vulkan wants it.
fn entry_name(entry: &str) -> Result<CString> {
    CString::new(entry).map_err(|_| Error::Invalid("entry point name contains a null".into()))
}

impl Targets for Vulkan {
    fn bound(&self, bindings: Bindings) -> &[Texture] {
        self.bindings.get(bindings.0).map_or(&[], |entry| &entry.targets)
    }

    fn written(&self, bindings: Bindings) -> &[Texture] {
        self.bindings.get(bindings.0).map_or(&[], |entry| &entry.written)
    }

    fn drawn(&self, texture: Texture) -> bool {
        self.textures.get(texture.0).is_some_and(|entry| entry.drawn)
    }
}

impl Device for Vulkan {
    fn adapter(&self) -> &Adapter {
        &self.adapter
    }

    fn create_buffer(
        &mut self,
        kind: BufferKind,
        size: u64,
        data: &[u8],
        dynamic: bool,
    ) -> Result<Buffer> {
        let usage = match kind {
            BufferKind::Vertex => vk::BufferUsageFlags::VERTEX_BUFFER,
            BufferKind::Index => vk::BufferUsageFlags::INDEX_BUFFER,
            BufferKind::Uniform => vk::BufferUsageFlags::UNIFORM_BUFFER,
            BufferKind::Storage => vk::BufferUsageFlags::STORAGE_BUFFER,
            BufferKind::Work => {
                vk::BufferUsageFlags::STORAGE_BUFFER
                    | vk::BufferUsageFlags::VERTEX_BUFFER
                    | vk::BufferUsageFlags::TRANSFER_SRC
            }
            BufferKind::Arguments => {
                vk::BufferUsageFlags::STORAGE_BUFFER | vk::BufferUsageFlags::INDIRECT_BUFFER
            }
        };
        let mut copies = vec![];
        if dynamic {
            for _ in 0..FRAMES {
                let mut raw = self.raw_buffer(size, usage, MemoryLocation::CpuToGpu)?;
                fill(&mut raw, 0, data)?;
                copies.push(raw);
            }
        } else {
            let raw = self.raw_buffer(
                size,
                usage | vk::BufferUsageFlags::TRANSFER_DST,
                MemoryLocation::GpuOnly,
            )?;
            if !data.is_empty() {
                let (source, size) = self.staging(std::iter::once(data))?;
                let to = UploadTarget::Buffer(raw.buffer);
                self.uploads.push(Upload { source, size, to });
            }
            copies.push(raw);
        }
        let entry = BufferEntry { kind, size, copies, latest: 0, written: None };
        Ok(Buffer(self.buffers.insert(entry)))
    }

    fn write_buffer(&mut self, buffer: Buffer, data: &[u8]) -> Result<()> {
        let count = self.count;
        let slot = self.slot();
        let entry = self.buffers.get_mut(buffer.0).ok_or_else(|| missing("buffer"))?;
        if data.len() as u64 > entry.size || entry.copies.len() != FRAMES {
            return Err(Error::Invalid("write does not fit the buffer".into()));
        }
        entry.latest = match entry.kind {
            // Descriptor sets are made per frame in flight, so these follow the frame.
            BufferKind::Uniform | BufferKind::Storage => slot,
            // These may keep their contents over many frames. The other copy was last used
            // before the previous write, which is at least two submissions ago.
            _ if entry.written == Some(count) => entry.latest,
            _ => (entry.latest + 1) % FRAMES,
        };
        entry.written = Some(count);
        fill(&mut entry.copies[entry.latest], 0, data)
    }

    fn send_buffer(&mut self, buffer: Buffer, data: &[u8]) -> Result<()> {
        let entry = self.buffers.get(buffer.0).ok_or_else(|| missing("buffer"))?;
        let [raw] = &entry.copies[..] else {
            return Err(Error::Invalid("a dynamic buffer is written".into()));
        };
        if data.len() as u64 > entry.size {
            return Err(Error::Invalid("write does not fit the buffer".into()));
        }
        let to = UploadTarget::Buffer(raw.buffer);
        let (source, size) = self.staging(std::iter::once(data))?;
        self.uploads.push(Upload { source, size, to });
        Ok(())
    }

    fn create_texture(&mut self, desc: &TextureDesc) -> Result<Texture> {
        if desc.shared {
            return Err(Error::Unsupported("shared targets on Vulkan".into()));
        }
        let target = desc.levels.is_empty();
        let mut usage = match (target, desc.format) {
            (false, _) => vk::ImageUsageFlags::TRANSFER_DST | vk::ImageUsageFlags::SAMPLED,
            (true, Format::Depth32Float) => {
                vk::ImageUsageFlags::DEPTH_STENCIL_ATTACHMENT
                    | vk::ImageUsageFlags::SAMPLED
                    | vk::ImageUsageFlags::TRANSFER_SRC
            }
            (true, _) => {
                vk::ImageUsageFlags::COLOR_ATTACHMENT
                    | vk::ImageUsageFlags::SAMPLED
                    | vk::ImageUsageFlags::TRANSFER_SRC
            }
        };
        if desc.stored {
            usage |= vk::ImageUsageFlags::STORAGE;
        }
        let [width, height] = desc.size;
        let info = vk::ImageCreateInfo::default()
            .image_type(vk::ImageType::TYPE_2D)
            .format(format(desc.format))
            .extent(vk::Extent3D { width, height, depth: 1 })
            .mip_levels(if target { desc.mips } else { desc.levels.len() as u32 })
            .array_layers(desc.layers.unwrap_or(1))
            .samples(vk::SampleCountFlags::TYPE_1)
            .usage(usage);
        // SAFETY: the memory fits the image's own requirements.
        let (image, memory) = unsafe {
            let image = self.device.create_image(&info, None)?;
            let memory = self.allocator.allocate(&AllocationCreateDesc {
                name: "texture",
                requirements: self.device.get_image_memory_requirements(image),
                location: MemoryLocation::GpuOnly,
                linear: false,
                allocation_scheme: AllocationScheme::GpuAllocatorManaged,
            });
            let memory = match memory {
                Ok(memory) => memory,
                Err(e) => {
                    self.device.destroy_image(image, None);
                    return Err(e.into());
                }
            };
            self.device.bind_image_memory(image, memory.memory(), memory.offset())?;
            (image, memory)
        };
        let view = self.create_view(image, desc, None)?;
        let (mut layers, mut stores) = (vec![], vec![]);
        if target {
            for layer in 0..desc.layers.unwrap_or(1) {
                layers.push(self.create_view(image, desc, Some((layer, 0)))?);
            }
            for mip in 0..if desc.stored { desc.mips } else { 0 } {
                stores.push(self.create_view(image, desc, Some((0, mip)))?);
            }
        } else {
            let mut regions = vec![];
            let mut offset = 0;
            for (level, data) in desc.levels.iter().enumerate() {
                regions.push(
                    vk::BufferImageCopy::default()
                        .buffer_offset(offset)
                        .image_subresource(
                            vk::ImageSubresourceLayers::default()
                                .aspect_mask(vk::ImageAspectFlags::COLOR)
                                .mip_level(level as u32)
                                .layer_count(1),
                        )
                        .image_extent(vk::Extent3D {
                            width: (width >> level).max(1),
                            height: (height >> level).max(1),
                            depth: 1,
                        }),
                );
                offset += data.len() as u64;
            }
            let (source, size) = self.staging(desc.levels.iter().copied())?;
            self.uploads.push(Upload { source, size, to: UploadTarget::Texture(image, regions) });
        }
        Ok(Texture(self.textures.insert(TextureEntry {
            image,
            view,
            layers,
            stores,
            memory,
            size: desc.size,
            format: desc.format,
            last: UNUSED,
            drawn: false,
        })))
    }

    fn open_shared_texture(&mut self, _: u64) -> Result<(Texture, [u32; 2], Format)> {
        Err(Error::Unsupported("shared targets on Vulkan".into()))
    }

    fn shared_handle(&self, _: Texture) -> Result<u64> {
        Err(Error::Unsupported("shared targets on Vulkan".into()))
    }

    fn create_pipeline(&mut self, desc: &PipelineDesc) -> Result<Pipeline> {
        let mut groups = vec![];
        for slots in &desc.shader.layout {
            let layout = self.set_layout(vk::PipelineBindPoint::GRAPHICS, slots)?;
            groups.push((layout, slots.clone()));
        }
        let mut code = vec![(
            vk::ShaderStageFlags::VERTEX,
            self.code(desc.shader, ShaderStage::Vertex, desc.vertex)?,
            entry_name(desc.vertex)?,
        )];
        if let Some(entry) = desc.fragment {
            let fragment = self.code(desc.shader, ShaderStage::Fragment, entry)?;
            code.push((vk::ShaderStageFlags::FRAGMENT, fragment, entry_name(entry)?));
        }
        let mut stream_info = vec![];
        let mut attributes = vec![];
        for (binding, stream) in (0..).zip(desc.streams) {
            stream_info.push(vk::VertexInputBindingDescription {
                binding,
                stride: stream.stride,
                input_rate: if stream.per_instance {
                    vk::VertexInputRate::INSTANCE
                } else {
                    vk::VertexInputRate::VERTEX
                },
            });
            attributes.extend(stream.attributes.iter().map(|&(location, format, offset)| {
                vk::VertexInputAttributeDescription {
                    location,
                    binding,
                    format: vertex_format(format),
                    offset,
                }
            }));
        }
        let input = vk::PipelineVertexInputStateCreateInfo::default()
            .vertex_binding_descriptions(&stream_info)
            .vertex_attribute_descriptions(&attributes);
        let assembly = vk::PipelineInputAssemblyStateCreateInfo::default()
            .topology(vk::PrimitiveTopology::TRIANGLE_LIST);
        let viewport =
            vk::PipelineViewportStateCreateInfo::default().viewport_count(1).scissor_count(1);
        let raster = vk::PipelineRasterizationStateCreateInfo::default()
            .cull_mode(if desc.two_sided {
                vk::CullModeFlags::NONE
            } else {
                vk::CullModeFlags::BACK
            })
            .front_face(vk::FrontFace::COUNTER_CLOCKWISE)
            .line_width(1.0);
        let samples = vk::PipelineMultisampleStateCreateInfo::default()
            .rasterization_samples(vk::SampleCountFlags::TYPE_1);
        let depth = vk::PipelineDepthStencilStateCreateInfo::default()
            .depth_test_enable(desc.depth != Depth::Off)
            .depth_write_enable(desc.depth == Depth::Write)
            .depth_compare_op(match desc.depth {
                Depth::Behind | Depth::Again => vk::CompareOp::GREATER_OR_EQUAL,
                _ => vk::CompareOp::GREATER,
            });
        use vk::BlendFactor as Factor;
        let factors = match desc.blend {
            Blend::Replace => [Factor::ONE, Factor::ZERO, Factor::ONE, Factor::ZERO],
            Blend::Over => {
                let rest = Factor::ONE_MINUS_SRC_ALPHA;
                [Factor::SRC_ALPHA, rest, Factor::ONE, rest]
            }
            Blend::Add => [Factor::SRC_ALPHA, Factor::ONE, Factor::ZERO, Factor::ONE],
            Blend::Multiply => [Factor::ZERO, Factor::SRC_COLOR, Factor::ZERO, Factor::ONE],
        };
        let replace = vk::PipelineColorBlendAttachmentState::default()
            .color_write_mask(vk::ColorComponentFlags::RGBA);
        let mut blend = vec![replace; desc.colors.len()];
        // Attachments may only differ with a feature that nothing here needs.
        if desc.blend != Blend::Replace
            && let Some(first) = blend.first_mut()
        {
            *first = replace
                .blend_enable(true)
                .src_color_blend_factor(factors[0])
                .dst_color_blend_factor(factors[1])
                .src_alpha_blend_factor(factors[2])
                .dst_alpha_blend_factor(factors[3]);
        }
        let blend = vk::PipelineColorBlendStateCreateInfo::default().attachments(&blend);
        let dynamic = vk::PipelineDynamicStateCreateInfo::default()
            .dynamic_states(&[vk::DynamicState::VIEWPORT, vk::DynamicState::SCISSOR]);
        let colors: Vec<_> = desc.colors.iter().map(|&color| format(color)).collect();
        let mut targets =
            vk::PipelineRenderingCreateInfo::default().color_attachment_formats(&colors);
        if desc.depth != Depth::Off {
            targets = targets.depth_attachment_format(format(Format::Depth32Float));
        }
        let layouts: Vec<_> = groups.iter().map(|g| g.0).collect();
        // SAFETY: naga validated the shaders, and every create info lives through its call.
        unsafe {
            let layout = self.device.create_pipeline_layout(
                &vk::PipelineLayoutCreateInfo::default().set_layouts(&layouts),
                None,
            )?;
            let mut modules = vec![];
            let mut stages = vec![];
            for (stage, code, entry) in &code {
                let info = vk::ShaderModuleCreateInfo::default().code(code);
                let module = self.device.create_shader_module(&info, None)?;
                modules.push(module);
                stages.push(
                    vk::PipelineShaderStageCreateInfo::default()
                        .stage(*stage)
                        .module(module)
                        .name(entry),
                );
            }
            let info = vk::GraphicsPipelineCreateInfo::default()
                .stages(&stages)
                .vertex_input_state(&input)
                .input_assembly_state(&assembly)
                .viewport_state(&viewport)
                .rasterization_state(&raster)
                .multisample_state(&samples)
                .depth_stencil_state(&depth)
                .color_blend_state(&blend)
                .dynamic_state(&dynamic)
                .layout(layout)
                .push_next(&mut targets);
            let mut guard = guard();
            let guarded = self.guards && desc.shader.foreign;
            let info = if guarded { info.push_next(&mut guard) } else { info };
            let made =
                self.device.create_graphics_pipelines(vk::PipelineCache::null(), &[info], None);
            for module in modules {
                self.device.destroy_shader_module(module, None);
            }
            match made {
                Ok(pipelines) => Ok(Pipeline(self.pipelines.insert(PipelineEntry {
                    pipeline: pipelines[0],
                    point: vk::PipelineBindPoint::GRAPHICS,
                    layout,
                    groups,
                }))),
                Err((_, e)) => {
                    self.device.destroy_pipeline_layout(layout, None);
                    Err(e.into())
                }
            }
        }
    }

    fn create_compute(&mut self, shader: &Shader, entry: &'static str) -> Result<Pipeline> {
        let point = vk::PipelineBindPoint::COMPUTE;
        let mut groups = vec![];
        for slots in &shader.layout {
            groups.push((self.set_layout(point, slots)?, slots.clone()));
        }
        let layouts: Vec<_> = groups.iter().map(|g| g.0).collect();
        let code = self.code(shader, ShaderStage::Compute, entry)?;
        let name = entry_name(entry)?;
        // SAFETY: naga validated the shader, and every create info lives through its call.
        unsafe {
            let info = vk::PipelineLayoutCreateInfo::default().set_layouts(&layouts);
            let layout = self.device.create_pipeline_layout(&info, None)?;
            let info = vk::ShaderModuleCreateInfo::default().code(&code);
            let module = self.device.create_shader_module(&info, None)?;
            let stage = vk::PipelineShaderStageCreateInfo::default()
                .stage(vk::ShaderStageFlags::COMPUTE)
                .module(module)
                .name(&name);
            let info = vk::ComputePipelineCreateInfo::default().stage(stage).layout(layout);
            let mut guard = guard();
            let guarded = self.guards && shader.foreign;
            let info = if guarded { info.push_next(&mut guard) } else { info };
            let made =
                self.device.create_compute_pipelines(vk::PipelineCache::null(), &[info], None);
            self.device.destroy_shader_module(module, None);
            match made {
                Ok(pipelines) => {
                    let entry = PipelineEntry { pipeline: pipelines[0], point, layout, groups };
                    Ok(Pipeline(self.pipelines.insert(entry)))
                }
                Err((_, e)) => {
                    self.device.destroy_pipeline_layout(layout, None);
                    Err(e.into())
                }
            }
        }
    }

    fn create_bindings(
        &mut self,
        pipeline: Pipeline,
        group: usize,
        resources: &[Resource],
    ) -> Result<Bindings> {
        let entry = self.pipelines.get(pipeline.0).ok_or_else(|| missing("pipeline"))?;
        let (layout, slots) = entry.groups.get(group).ok_or_else(|| missing("binding group"))?;
        let (layout, slots) = (*layout, slots.clone());
        if slots.len() != resources.len() {
            return Err(Error::Invalid(format!(
                "group {group} has {} bindings, not {}",
                slots.len(),
                resources.len()
            )));
        }
        let mut dynamic = false;
        let (mut targets, mut written) = (vec![], vec![]);
        for resource in resources {
            match resource {
                Resource::Buffer(b) => {
                    let buffer = self.buffers.get(b.0).ok_or_else(|| missing("buffer"))?;
                    dynamic |= buffer.copies.len() > 1;
                }
                Resource::Texture(t) => {
                    let texture = self.textures.get(t.0).ok_or_else(|| missing("texture"))?;
                    if texture.target() {
                        targets.push(*t);
                    }
                }
                Resource::Level(t, mip) => {
                    let texture = self.textures.get(t.0).ok_or_else(|| missing("texture"))?;
                    if texture.stores.len() <= *mip as usize {
                        return Err(missing("mip level to write to"));
                    }
                    if !written.contains(t) {
                        written.push(*t);
                    }
                }
                Resource::Sampler(_) => {}
            }
        }
        let (pool, sets) = self.allocate_sets(layout, if dynamic { FRAMES } else { 1 })?;
        for (copy, &set) in sets.iter().enumerate() {
            for (slot, resource) in slots.iter().zip(resources) {
                let mut buffers = [vk::DescriptorBufferInfo::default().range(vk::WHOLE_SIZE)];
                let mut images = [vk::DescriptorImageInfo::default().image_layout(SAMPLED.layout)];
                let mut write = vk::WriteDescriptorSet::default()
                    .dst_set(set)
                    .dst_binding(slot.binding)
                    .descriptor_type(descriptor_type(slot.kind));
                match resource {
                    Resource::Buffer(b) => {
                        let copies =
                            &self.buffers.get(b.0).ok_or_else(|| missing("buffer"))?.copies;
                        buffers[0].buffer = copies[copy % copies.len()].buffer;
                        write = write.buffer_info(&buffers);
                    }
                    Resource::Texture(t) => {
                        images[0].image_view =
                            self.textures.get(t.0).ok_or_else(|| missing("texture"))?.view;
                        write = write.image_info(&images);
                    }
                    Resource::Level(t, mip) => {
                        let texture = self.textures.get(t.0).ok_or_else(|| missing("texture"))?;
                        images[0].image_view = texture.stores[*mip as usize];
                        images[0].image_layout = STORED.layout;
                        write = write.image_info(&images);
                    }
                    Resource::Sampler(sampler) => {
                        images[0].sampler = self.samplers[*sampler as usize];
                        write = write.image_info(&images);
                    }
                }
                // SAFETY: the set is new, and the resources are alive.
                unsafe { self.device.update_descriptor_sets(&[write], &[]) };
            }
        }
        Ok(Bindings(self.bindings.insert(BindingsEntry { pool, sets, targets, written })))
    }

    fn destroy_buffer(&mut self, buffer: Buffer) {
        let Some(entry) = self.buffers.remove(buffer.0) else { return };
        for raw in entry.copies {
            self.cancel(|to| matches!(to, UploadTarget::Buffer(b) if *b == raw.buffer));
            self.retire(Garbage::Buffer(raw));
        }
    }

    fn destroy_texture(&mut self, texture: Texture) {
        let Some(entry) = self.textures.remove(texture.0) else { return };
        self.cancel(|to| matches!(to, UploadTarget::Texture(i, _) if *i == entry.image));
        self.finish_screens(entry.image);
        self.retire(Garbage::Texture(entry));
    }

    fn destroy_bindings(&mut self, bindings: Bindings) {
        if let Some(entry) = self.bindings.remove(bindings.0) {
            self.retire(Garbage::Sets(entry.pool, entry.sets));
        }
    }

    fn destroy_pipeline(&mut self, pipeline: Pipeline) {
        if let Some(entry) = self.pipelines.remove(pipeline.0) {
            self.retire(Garbage::Pipeline(entry));
        }
    }

    fn begin(&mut self) -> Result<()> {
        let slot = self.slot();
        if self.frames[slot].submitted {
            let fence = [self.frames[slot].fence];
            // SAFETY: the fence was handed to a submission.
            unsafe {
                self.device.wait_for_fences(&fence, true, u64::MAX)?;
                self.device.reset_fences(&fence)?;
            }
            self.frames[slot].submitted = false;
            self.collect(slot)?;
        }
        for garbage in std::mem::take(&mut self.frames[slot].garbage) {
            self.free(garbage);
        }
        Ok(())
    }

    fn is_behind(&self) -> Result<bool> {
        let frame = &self.frames[self.slot()];
        // SAFETY: the fence is alive.
        Ok(frame.submitted && !unsafe { self.device.get_fence_status(frame.fence)? })
    }

    fn submit(&mut self, work: &[Work], report: Option<Buffer>) -> Result<()> {
        self.run(|vulkan| {
            work.iter().zip(spans(work)).try_for_each(|(work, span)| match work {
                Work::Draw(pass) => vulkan.record_pass(pass, span),
                Work::Compute { name, dispatches } => vulkan.record_compute(name, dispatches, span),
            })?;
            report.map_or(Ok(()), |report| vulkan.record_report(report))
        })
    }

    fn wait(&mut self) -> Result<()> {
        // SAFETY: the device is alive, and one thread owns its queue.
        unsafe { self.device.device_wait_idle()? };
        // The older one first, so that what is known of the newer one stays. Dropping a device that
        // was never complete comes here too.
        for offset in 0..self.frames.len() {
            let slot = (self.slot() + offset) % FRAMES;
            if self.frames[slot].submitted {
                self.collect(slot)?;
            }
        }
        Ok(())
    }

    fn create_screen(&mut self, desc: &ScreenDesc) -> Result<Screen> {
        self.make_screen(desc)
    }

    fn show(&mut self, screen: Screen, texture: Texture, waits: bool) -> Result<Shown> {
        self.show_texture(screen, texture, waits)
    }

    fn set_synced(&mut self, screen: Screen, synced: bool) -> Result<()> {
        let entry = self.screens.get_mut(screen.0).and_then(Option::as_mut);
        entry.ok_or_else(|| missing("screen"))?.set_synced(synced);
        Ok(())
    }

    fn destroy_screen(&mut self, screen: Screen) {
        if let Some(entry) = self.screens.remove(screen.0).flatten() {
            self.free_screen(entry);
        }
    }

    fn timings(&self) -> &[(&'static str, f32)] {
        &self.timings
    }

    fn reported(&self) -> Option<[u32; REPORT]> {
        self.reported
    }

    fn read_texture(&mut self, texture: Texture) -> Result<Vec<u8>> {
        let entry = self.textures.get(texture.0).ok_or_else(|| missing("texture"))?;
        let [width, height] = entry.size;
        let (row, rows) = entry.format.rows(width, height);
        let size = u64::from(row) * u64::from(rows);
        let (image, aspect) = (entry.image, aspect(entry.format));
        let mut raw =
            self.raw_buffer(size, vk::BufferUsageFlags::TRANSFER_DST, MemoryLocation::GpuToCpu)?;
        self.begin()?;
        let target = raw.buffer;
        self.run(|vulkan| {
            vulkan.transition(texture, COPY_FROM, true)?;
            let region = vk::BufferImageCopy::default()
                .image_subresource(
                    vk::ImageSubresourceLayers::default().aspect_mask(aspect).layer_count(1),
                )
                .image_extent(vk::Extent3D { width, height, depth: 1 });
            let read = vk::MemoryBarrier2::default()
                .src_stage_mask(vk::PipelineStageFlags2::COPY)
                .src_access_mask(vk::AccessFlags2::TRANSFER_WRITE)
                .dst_stage_mask(vk::PipelineStageFlags2::HOST)
                .dst_access_mask(vk::AccessFlags2::HOST_READ);
            let commands = vulkan.frames[vulkan.slot()].commands;
            // SAFETY: the buffer holds the whole image, which `transition` made readable.
            unsafe {
                vulkan.device.cmd_copy_image_to_buffer(
                    commands,
                    image,
                    COPY_FROM.layout,
                    target,
                    &[region],
                );
                vulkan.device.cmd_pipeline_barrier2(
                    commands,
                    &vk::DependencyInfo::default().memory_barriers(&[read]),
                );
            }
            Ok(())
        })?;
        self.wait()?;
        let mapped = raw.memory.mapped_slice_mut();
        let bytes = mapped.and_then(|m| m.get(..size as usize)).map(<[u8]>::to_vec);
        self.free(Garbage::Buffer(raw));
        bytes.ok_or_else(|| Error::Device("Vulkan memory: buffer is not mapped".into()))
    }

    fn messages(&mut self) -> Vec<String> {
        let text = self.messenger.as_ref().and_then(|m| m.text.lock().ok());
        text.map(|mut text| std::mem::take(&mut *text)).unwrap_or_default()
    }
}

impl Vulkan {
    /// Forgets uploads into a resource that is about to go away.
    fn cancel(&mut self, matches: impl Fn(&UploadTarget) -> bool) {
        let (gone, kept) = std::mem::take(&mut self.uploads)
            .into_iter()
            .partition::<Vec<_>, _>(|upload| matches(&upload.to));
        self.uploads = kept;
        for upload in gone {
            self.free(Garbage::Buffer(upload.source));
        }
    }
}

impl Drop for Vulkan {
    fn drop(&mut self) {
        for entry in self.screens.drain().flatten().collect::<Vec<_>>() {
            self.free_screen(entry);
        }
        // Nothing can be done about a failure here; the driver frees the rest with the device.
        let _ = self.wait();
        let mut garbage: Vec<_> =
            self.frames.iter_mut().flat_map(|f| std::mem::take(&mut f.garbage)).collect();
        garbage.extend(
            std::mem::take(&mut self.uploads).into_iter().map(|u| Garbage::Buffer(u.source)),
        );
        garbage.extend(self.frames.iter_mut().filter_map(|f| f.report.take()).map(Garbage::Buffer));
        garbage.extend(self.buffers.drain().flat_map(|b| b.copies).map(Garbage::Buffer));
        garbage.extend(self.textures.drain().map(Garbage::Texture));
        for item in garbage {
            self.free(item);
        }
        // SAFETY: the device is idle, and everything made from it is destroyed before it.
        unsafe {
            for entry in self.pipelines.drain() {
                self.device.destroy_pipeline(entry.pipeline, None);
                self.device.destroy_pipeline_layout(entry.layout, None);
            }
            for pool in self.descriptor_pools.drain(..) {
                self.device.destroy_descriptor_pool(pool, None);
            }
            for (_, layout) in self.set_layouts.drain() {
                self.device.destroy_descriptor_set_layout(layout, None);
            }
            for sampler in self.samplers.drain(..) {
                self.device.destroy_sampler(sampler, None);
            }
            for frame in &self.frames {
                self.device.destroy_query_pool(frame.queries, None);
                self.device.destroy_fence(frame.fence, None);
                self.device.destroy_command_pool(frame.pool, None);
            }
            ManuallyDrop::drop(&mut self.allocator);
            self.device.destroy_device(None);
            if let Some(messenger) = self.messenger.take() {
                messenger.instance.destroy_debug_utils_messenger(messenger.messenger, None);
                // Among them, what was still alive when the device went. Nobody can ask for these.
                for text in messenger.text.lock().iter().flat_map(|text| text.iter()) {
                    eprintln!("{text}");
                }
            }
            self.instance.destroy_instance(None);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    /// Copies one buffer to the next and on to a third, with or without waiting in between.
    fn copy_twice(barrier: bool) -> Vec<String> {
        let options = DeviceOptions { validation: true, ..Default::default() };
        let mut vulkan = Vulkan::new(&options).unwrap();
        assert!(vulkan.adapter.validation, "{}", crate::NO_VALIDATION);
        let usage = vk::BufferUsageFlags::TRANSFER_SRC | vk::BufferUsageFlags::TRANSFER_DST;
        let buffers =
            [(); 3].map(|()| vulkan.raw_buffer(256, usage, MemoryLocation::GpuOnly).unwrap());
        let [a, b, c] = [0, 1, 2].map(|i| buffers[i].buffer);
        vulkan.begin().unwrap();
        vulkan
            .run(|vulkan| {
                let commands = vulkan.frames[vulkan.slot()].commands;
                let region = [vk::BufferCopy::default().size(256)];
                let copied = [vk::MemoryBarrier2::default()
                    .src_stage_mask(vk::PipelineStageFlags2::COPY)
                    .src_access_mask(vk::AccessFlags2::TRANSFER_WRITE)
                    .dst_stage_mask(vk::PipelineStageFlags2::COPY)
                    .dst_access_mask(vk::AccessFlags2::TRANSFER_READ)];
                let copied = vk::DependencyInfo::default().memory_barriers(&copied);
                // SAFETY: the buffers are alive and as long as the region.
                unsafe {
                    vulkan.device.cmd_copy_buffer(commands, a, b, &region);
                    if barrier {
                        vulkan.device.cmd_pipeline_barrier2(commands, &copied);
                    }
                    vulkan.device.cmd_copy_buffer(commands, b, c, &region);
                }
                Ok(())
            })
            .unwrap();
        vulkan.wait().unwrap();
        for buffer in buffers {
            vulkan.free(Garbage::Buffer(buffer));
        }
        vulkan.messages()
    }

    #[test]
    #[ignore = "needs a graphics card and the Vulkan validation layer"]
    fn validation_notices_a_missing_barrier() {
        let messages = copy_twice(false);
        assert!(
            messages.iter().any(|m| m.contains("SYNC-HAZARD-READ-AFTER-WRITE")),
            "{messages:?}"
        );
    }

    #[test]
    #[ignore = "needs a graphics card and the Vulkan validation layer"]
    fn validation_is_quiet_with_the_barrier() {
        assert_eq!(copy_twice(true), [""; 0]);
    }

    #[test]
    fn an_unfinished_driver_search_is_repeated() {
        let answers = Cell::new(0);
        let settled = settled("call", || {
            answers.set(answers.get() + 1);
            if answers.get() < 4 { Err(vk::Result::INCOMPLETE) } else { Ok(answers.get()) }
        });
        assert_eq!(settled.unwrap(), 4);
    }

    #[test]
    fn other_errors_are_returned_at_once_with_the_call() {
        let error = settled::<()>("vkCall", || Err(vk::Result::ERROR_INCOMPATIBLE_DRIVER));
        assert!(error.unwrap_err().to_string().contains("vkCall"));
    }

    #[test]
    fn a_search_that_never_finishes_is_an_error() {
        assert!(settled::<()>("vkCall", || Err(vk::Result::INCOMPLETE)).is_err());
    }
}
