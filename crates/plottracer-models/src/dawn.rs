//! The library that speaks to a graphics card (Dawn, `libwebgpu_dawn.so`), opened when a card is first tried.
//!
//! Linked the ordinary way it would have to be there, and fit the system's glibc, before the program could start at
//! all. Here ONNX Runtime's calls into it go through a table that is filled from the library beside the program; without
//! it the models stay on the CPU. The names are the ones ONNX Runtime's library leaves open and Dawn's defines, all of
//! them functions; `packaging/build-program.sh` fails if a newer ONNX Runtime asks for one that is not listed.
use std::ffi::{c_char, c_int, c_void, CStr, CString};
use std::sync::OnceLock;

/// The names in order, the table, and for each name a function that jumps to where the table says.
macro_rules! calls {
    ($($name:literal)*) => {
        const NAMES: &[&str] = &[$($name),*];
        std::arch::global_asm!(
            ".bss", ".balign 8", ".globl plottracer_dawn_table", ".hidden plottracer_dawn_table", "plottracer_dawn_table:",
            $(concat!(".Ldawn_", $name, ": .skip 8"),)*
            ".text",
            $(concat!(".globl ", $name, "\n.hidden ", $name, "\n.type ", $name, ", @function\n.balign 16\n", $name, ":\nendbr64\njmpq *.Ldawn_", $name, "(%rip)\n.size ", $name, ", .-", $name),)*
            options(att_syntax)
        );
    };
}
calls! {
    "_ZN4dawn6native22DawnInstanceDescriptorC1Ev" "_ZN4dawn6native7AdapterD1Ev" "_ZN4dawn6native8GetProcsEv"
    "_ZN4dawn6native8InstanceC1EPNS0_12InstanceBaseE" "_ZN4dawn6native8InstanceD1Ev" "_ZNK4dawn6native7Adapter3GetEv"
    "_ZNK4dawn6native8Instance17EnumerateAdaptersEPKN4wgpu21RequestAdapterOptionsE" "wgpuAdapterAddRef"
    "wgpuAdapterGetInfo" "wgpuAdapterGetLimits" "wgpuAdapterHasFeature" "wgpuAdapterInfoFreeMembers"
    "wgpuAdapterPropertiesMemoryHeapsFreeMembers" "wgpuAdapterPropertiesSubgroupMatrixConfigsFreeMembers"
    "wgpuAdapterRelease" "wgpuAdapterRequestDevice" "wgpuBindGroupLayoutAddRef" "wgpuBindGroupLayoutRelease"
    "wgpuBindGroupRelease" "wgpuBufferAddRef" "wgpuBufferDestroy" "wgpuBufferGetConstMappedRange"
    "wgpuBufferGetMapState" "wgpuBufferGetMappedRange" "wgpuBufferGetSize" "wgpuBufferGetUsage" "wgpuBufferMapAsync"
    "wgpuBufferRelease" "wgpuBufferUnmap" "wgpuCommandBufferRelease" "wgpuCommandEncoderBeginComputePass"
    "wgpuCommandEncoderClearBuffer" "wgpuCommandEncoderCopyBufferToBuffer" "wgpuCommandEncoderFinish"
    "wgpuCommandEncoderRelease" "wgpuCommandEncoderResolveQuerySet" "wgpuComputePassEncoderDispatchWorkgroups"
    "wgpuComputePassEncoderDispatchWorkgroupsIndirect" "wgpuComputePassEncoderEnd" "wgpuComputePassEncoderRelease"
    "wgpuComputePassEncoderSetBindGroup" "wgpuComputePassEncoderSetPipeline" "wgpuComputePassEncoderWriteTimestamp"
    "wgpuComputePipelineAddRef" "wgpuComputePipelineRelease" "wgpuCreateInstance" "wgpuDeviceAddRef"
    "wgpuDeviceCreateBindGroup" "wgpuDeviceCreateBindGroupLayout" "wgpuDeviceCreateBuffer"
    "wgpuDeviceCreateCommandEncoder" "wgpuDeviceCreateComputePipelineAsync" "wgpuDeviceCreatePipelineLayout"
    "wgpuDeviceCreateQuerySet" "wgpuDeviceCreateShaderModule" "wgpuDeviceGetAdapterInfo" "wgpuDeviceGetFeatures"
    "wgpuDeviceGetLimits" "wgpuDeviceGetLostFuture" "wgpuDeviceGetQueue" "wgpuDevicePopErrorScope"
    "wgpuDevicePushErrorScope" "wgpuDeviceRelease" "wgpuInstanceAddRef" "wgpuInstanceRelease"
    "wgpuInstanceRequestAdapter" "wgpuInstanceWaitAny" "wgpuPipelineLayoutAddRef" "wgpuPipelineLayoutRelease"
    "wgpuQuerySetAddRef" "wgpuQuerySetRelease" "wgpuQueueOnSubmittedWorkDone" "wgpuQueueRelease" "wgpuQueueSubmit"
    "wgpuQueueWriteBuffer" "wgpuShaderModuleAddRef" "wgpuShaderModuleRelease" "wgpuSupportedFeaturesFreeMembers"
    "wgpuSurfaceRelease"
}

extern "C" {
    static mut plottracer_dawn_table: [*mut c_void; NAMES.len()];
    fn dlopen(file: *const c_char, flags: c_int) -> *mut c_void;
    fn dlsym(library: *mut c_void, name: *const c_char) -> *mut c_void;
    fn dlerror() -> *const c_char;
}
const RTLD_NOW: c_int = 2;

fn why() -> String {
    // SAFETY: dlerror gives a string that stays until this thread's next dl call, or nothing
    let e = unsafe { dlerror() };
    if e.is_null() {
        return "it could not be opened".into();
    }
    unsafe { CStr::from_ptr(e) }.to_string_lossy().into_owned()
}

/// Fill the table, once. Nothing may be asked of a card before this has said yes.
pub(crate) fn open() -> Result<(), String> {
    static OPENED: OnceLock<Result<(), String>> = OnceLock::new();
    OPENED.get_or_init(|| fill(&beside_the_program())).clone()
}

fn beside_the_program() -> std::path::PathBuf {
    let folder = std::env::current_exe().ok().and_then(|p| p.canonicalize().ok()).and_then(|p| p.parent().map(std::path::Path::to_path_buf));
    folder.unwrap_or_default().join("libwebgpu_dawn.so")
}

fn fill(file: &std::path::Path) -> Result<(), String> {
    use std::os::unix::ffi::OsStrExt;
    if !file.is_file() {
        return Err(format!("{} is missing", file.display()));
    }
    let path = CString::new(file.as_os_str().as_bytes()).map_err(|e| e.to_string())?;
    // SAFETY: the library is the one shipped with the program, and stays open as long as it runs
    let library = unsafe { dlopen(path.as_ptr(), RTLD_NOW) };
    if library.is_null() {
        return Err(why());
    }
    let mut found = [std::ptr::null_mut(); NAMES.len()];
    for (to, name) in found.iter_mut().zip(NAMES) {
        let c = CString::new(*name).map_err(|e| e.to_string())?;
        // SAFETY: an open library and a string that ends
        *to = unsafe { dlsym(library, c.as_ptr()) };
        if to.is_null() {
            return Err(format!("it has no {name}"));
        }
    }
    // SAFETY: written once, inside `open`'s lock, before ONNX Runtime makes its first call through it
    unsafe { *std::ptr::addr_of_mut!(plottracer_dawn_table) = found };
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_library_that_is_missing_or_is_not_one_is_a_reason_and_no_fault() {
        let dir = std::env::temp_dir().join(format!("plottracer-dawn-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("libwebgpu_dawn.so");
        assert!(fill(&file).unwrap_err().contains("is missing"));
        std::fs::write(&file, "not a library").unwrap();
        assert!(!fill(&file).unwrap_err().is_empty());
        std::fs::remove_file(&file).unwrap();
        std::fs::remove_dir(&dir).unwrap();
    }
}
