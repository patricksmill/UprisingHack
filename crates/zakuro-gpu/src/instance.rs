//! the system's Vulkan library and an instance of it, on any host incl macOS,
//! where Vulkan is MoltenVK over Metal and only shows up to an instance that asks for portable drivers

use ash::vk;
use std::ffi::{c_char, CStr};

#[cfg(target_os = "android")]
static ANDROID_ENTRY: std::sync::OnceLock<ash::Entry> = std::sync::OnceLock::new();

/// # Safety
/// The pointer must be vkGetInstanceProcAddr from a process-lifetime loader.
/// Call once during Application startup, before creating either Vulkan backend.
#[cfg(target_os = "android")]
pub unsafe fn install_android_loader(address: usize) -> Result<String, String> {
    if address == 0 { return Err("missing vkGetInstanceProcAddr".into()); }
    let entry = unsafe { ash::Entry::from_static_fn(ash::StaticFn {
        get_instance_proc_addr: std::mem::transmute::<usize, vk::PFN_vkGetInstanceProcAddr>(address),
    }) };
    let app = vk::ApplicationInfo::default().application_name(c"Turnip probe").api_version(vk::API_VERSION_1_3);
    let instance = new(&entry, &app, &[]).map_err(|e| format!("probe instance {e:?}"))?;
    // SAFETY: no queues or objects outlive the temporary probe instance.
    let selected = unsafe {
        let found = instance.enumerate_physical_devices().unwrap_or_default().into_iter()
            .find(|&gpu| instance.get_physical_device_properties(gpu).api_version >= vk::API_VERSION_1_3)
            .map(|gpu| android_device(&instance, gpu));
        instance.destroy_instance(None);
        found
    }.ok_or("custom loader exposed no Vulkan 1.3 device")?;
    ANDROID_ENTRY.set(entry).map_err(|_| "loader already installed")?;
    Ok(selected)
}

#[cfg(target_os = "android")]
pub(crate) fn android_device(instance: &ash::Instance, gpu: vk::PhysicalDevice) -> String {
    // SAFETY: gpu was selected on this instance. Driver properties are core in 1.2.
    let p = unsafe { instance.get_physical_device_properties(gpu) };
    let v = p.api_version;
    let mut driver = vk::PhysicalDeviceDriverProperties::default();
    if v >= vk::API_VERSION_1_2 {
        let mut properties = vk::PhysicalDeviceProperties2::default().push_next(&mut driver);
        unsafe { instance.get_physical_device_properties2(gpu, &mut properties) };
    }
    format!("{} · Vulkan {}.{}.{} · driver {} {} ({:#x})",
        p.device_name_as_c_str().unwrap_or_default().to_string_lossy(),
        vk::api_version_major(v), vk::api_version_minor(v), vk::api_version_patch(v),
        driver.driver_name_as_c_str().unwrap_or_default().to_string_lossy(),
        driver.driver_info_as_c_str().unwrap_or_default().to_string_lossy(), p.driver_version)
}

/// where macOS keeps a Vulkan library when the loader's own name finds none,
/// Homebrew's on Apple silicon and on Intel, then MoltenVK by itself,
/// a program can start straight from it w/o the loader
#[cfg(target_os = "macos")]
const MACOS_LIBRARIES: [&str; 4] = [
    "/opt/homebrew/lib/libvulkan.1.dylib",
    "/usr/local/lib/libvulkan.1.dylib",
    "/opt/homebrew/lib/libMoltenVK.dylib",
    "/usr/local/lib/libMoltenVK.dylib",
];

/// the MoltenVK Zakuro.app ships w/, in its Frameworks folder, it asks nothing of the computer
#[cfg(target_os = "macos")]
fn bundled() -> Option<std::path::PathBuf> {
    let program = std::env::current_exe().ok()?;
    Some(program.parent()?.parent()?.join("Frameworks/libMoltenVK.dylib"))
}

/// AMD's layer for laptops w/ two GPUs shows programs just the one it went for, often the slow one
/// w/ this set it stays out of the way and we get to pick, unless the player set it b4
#[cfg(windows)]
fn show_every_gpu() {
    const LAYER_OFF: &str = "DISABLE_LAYER_AMD_SWITCHABLE_GRAPHICS_1";
    if std::env::var_os(LAYER_OFF).is_none() {
        // safe bc windows keeps its environment behind a lock
        unsafe { std::env::set_var(LAYER_OFF, "1") };
    }
}

/// the system's Vulkan library by the loader's name, or on macOS the one Zakuro.app ships w/ first,
/// then from where Homebrew and the Vulkan SDK put it
/// the error is the one for the loader's name, which says where it looked
pub(crate) fn entry() -> Result<ash::Entry, ash::LoadingError> {
    #[cfg(windows)]
    show_every_gpu();
    #[cfg(target_os = "android")]
    if let Some(entry) = ANDROID_ENTRY.get() {
        return Ok(entry.clone());
    }
    #[cfg(target_os = "macos")]
    if let Some(path) = bundled().filter(|path| path.is_file()) {
        // safe bc it's a Vulkan library at a path of its own
        if let Ok(entry) = unsafe { ash::Entry::load_from(path) } {
            return Ok(entry);
        }
    }
    // safe bc loading the system's Vulkan library is the documented way to start
    let error = match unsafe { ash::Entry::load() } {
        Ok(entry) => return Ok(entry),
        Err(error) => error,
    };
    #[cfg(target_os = "macos")]
    for path in MACOS_LIBRARIES {
        // safe for the same reason, a Vulkan library at a path of its own
        if let Ok(entry) = unsafe { ash::Entry::load_from(path) } {
            return Ok(entry);
        }
    }
    Err(error)
}

/// an instance w/ the extensions given, plus the drivers that implement Vulkan on top of another API (MoltenVK's)
/// when the library lists them apart, like the loader does from 1.3.216 on
pub(crate) fn new(entry: &ash::Entry, application: &vk::ApplicationInfo, extensions: &[*const c_char]) -> ash::prelude::VkResult<ash::Instance> {
    // safe bc it's a query of the library w/ no layer named
    let available = unsafe { entry.enumerate_instance_extension_properties(None) }.unwrap_or_default();
    let has = |name: &CStr| available.iter().any(|e| e.extension_name_as_c_str() == Ok(name));
    let portable = has(ash::khr::portability_enumeration::NAME);
    let mut extensions = extensions.to_vec();
    let mut flags = vk::InstanceCreateFlags::empty();
    if portable {
        extensions.push(ash::khr::portability_enumeration::NAME.as_ptr());
        flags |= vk::InstanceCreateFlags::ENUMERATE_PORTABILITY_KHR;
    }
    if has(ash::ext::swapchain_colorspace::NAME)
        && !extensions
            .iter()
            .any(|&ptr| unsafe { CStr::from_ptr(ptr) } == ash::ext::swapchain_colorspace::NAME)
    {
        extensions.push(ash::ext::swapchain_colorspace::NAME.as_ptr());
    }
    let info = vk::InstanceCreateInfo::default().application_info(application).enabled_extension_names(&extensions).flags(flags);
    // safe bc these are extensions the library lists, the caller's included
    unsafe { entry.create_instance(&info, None) }
}

/// the extension a device made on a GPU has to be made w/ when the GPU only does part of Vulkan (like MoltenVK's), none on any other
pub(crate) fn portability_subset(instance: &ash::Instance, physical: vk::PhysicalDevice) -> Option<&'static CStr> {
    // safe bc it's a query on a GPU of the instance
    let available = unsafe { instance.enumerate_device_extension_properties(physical) }.unwrap_or_default();
    available
        .iter()
        .any(|e| e.extension_name_as_c_str() == Ok(ash::khr::portability_subset::NAME))
        .then_some(ash::khr::portability_subset::NAME)
}
