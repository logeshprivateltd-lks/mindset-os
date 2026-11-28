//! Virtual Machine & Software Renderer Detection Utilities
//!
//! Detects hypervisor environments (VirtualBox, VMware, QEMU, KVM, Hyper-V, Xen)
//! and software GL/Vulkan rasterizers (`llvmpipe`, `lavapipe`, `SwiftShader`,
//! `LIBGL_ALWAYS_SOFTWARE`) so MindSet OS can enforce `ICED_BACKEND=tiny-skia`,
//! opaque non-composited surfaces, clamped Liquidmorphism alpha, and browser
//! `--disable-gpu --disable-gpu-compositing` flags.

const VM_DMI_MARKERS: &[&str] = &[
    "virtualbox",
    "innotek",
    "oracle",
    "qemu",
    "kvm",
    "vmware",
    "bochs",
    "hyper-v",
    "microsoft corporation",
    "xen",
];

const SOFTWARE_RENDERER_MARKERS: &[&str] = &[
    "llvmpipe",
    "lavapipe",
    "swiftshader",
    "swrast",
    "softpipe",
    "vmsvga",
    "svga3d",
    "virgl",
];

/// Returns `true` when DMI strings match common hypervisors whose Linux X11/Openbox
/// stacks often suffer from software Vulkan (`lavapipe`) or OpenGL black/white swapchains.
pub fn is_vm_dmi_marker(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    VM_DMI_MARKERS.iter().any(|marker| lower.contains(marker))
}

/// Returns `true` when `text` matches either a hypervisor marker or a software
/// renderer adapter/driver string (e.g., `"VirtualBox"`, `"VMware"`, `"QEMU"`, `"llvmpipe"`).
pub fn is_vm_or_software_renderer_marker(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    VM_DMI_MARKERS.iter().any(|marker| lower.contains(marker))
        || SOFTWARE_RENDERER_MARKERS
            .iter()
            .any(|marker| lower.contains(marker))
}

/// Returns `true` when a `LIBGL_ALWAYS_SOFTWARE`-style environment value enables
/// software rendering (`1`, `true`, `yes`, `on`, or a renderer marker like `llvmpipe`).
pub fn is_software_gl_env_value(val: &str) -> bool {
    let lower = val.trim().to_ascii_lowercase();
    matches!(lower.as_str(), "1" | "true" | "yes" | "on")
        || is_vm_or_software_renderer_marker(&lower)
}

/// Pure, side-effect-free evaluation of VM / software-renderer indicators.
pub fn detect_vm_or_software_from(
    dmi_texts: &[&str],
    cmdline: Option<&str>,
    libgl_always_software: Option<&str>,
    wgpu_adapter_name: Option<&str>,
    mesa_driver_override: Option<&str>,
) -> bool {
    if dmi_texts
        .iter()
        .any(|text| is_vm_or_software_renderer_marker(text))
    {
        return true;
    }
    if cmdline
        .map(|cmd| cmd.split_whitespace().any(|tok| tok == "nomodeset"))
        .unwrap_or(false)
    {
        return true;
    }
    if libgl_always_software
        .map(is_software_gl_env_value)
        .unwrap_or(false)
    {
        return true;
    }
    if wgpu_adapter_name
        .map(is_vm_or_software_renderer_marker)
        .unwrap_or(false)
    {
        return true;
    }
    if mesa_driver_override
        .map(is_vm_or_software_renderer_marker)
        .unwrap_or(false)
    {
        return true;
    }
    false
}

/// Inspects DMI metadata (on Linux `/sys/class/dmi/id/product_name`, `sys_vendor`,
/// `board_vendor`, `/proc/cmdline`) and `LIBGL_ALWAYS_SOFTWARE` / `WGPU_ADAPTER_NAME` /
/// `MESA_LOADER_DRIVER_OVERRIDE` for VM or software renderer indicators.
pub fn is_vm_or_software_renderer() -> bool {
    #[cfg(target_os = "linux")]
    let (dmi_owned, cmdline_owned): (Vec<String>, Option<String>) = {
        let dmi_paths = [
            "/sys/class/dmi/id/product_name",
            "/sys/class/dmi/id/sys_vendor",
            "/sys/class/dmi/id/board_vendor",
        ];
        let texts = dmi_paths
            .iter()
            .filter_map(|p| std::fs::read_to_string(p).ok())
            .collect();
        let cmd = std::fs::read_to_string("/proc/cmdline").ok();
        (texts, cmd)
    };

    #[cfg(not(target_os = "linux"))]
    let (dmi_owned, cmdline_owned): (Vec<String>, Option<String>) = (Vec::new(), None);

    let dmi_refs: Vec<&str> = dmi_owned.iter().map(String::as_str).collect();
    let libgl = std::env::var("LIBGL_ALWAYS_SOFTWARE").ok();
    let wgpu_adapter = std::env::var("WGPU_ADAPTER_NAME").ok();
    let mesa_driver = std::env::var("MESA_LOADER_DRIVER_OVERRIDE").ok();

    detect_vm_or_software_from(
        &dmi_refs,
        cmdline_owned.as_deref(),
        libgl.as_deref(),
        wgpu_adapter.as_deref(),
        mesa_driver.as_deref(),
    )
}

/// Returns `true` when low-VRAM / low-overhead mode or a VM/software renderer is active.
pub fn is_low_vram_or_vm_mode() -> bool {
    std::env::var("MINDSET_LOW_OVERHEAD").ok().as_deref() == Some("1")
        || is_vm_or_software_renderer()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_vm_and_software_renderer_marker_detection() {
        assert!(is_vm_dmi_marker("VirtualBox"));
        assert!(is_vm_dmi_marker("VMware Virtual Platform"));
        assert!(is_vm_dmi_marker("QEMU Standard PC (Q35 + ICH9, 2009)"));
        assert!(!is_vm_dmi_marker("Lenovo ThinkPad X1 Carbon"));

        assert!(is_vm_or_software_renderer_marker("VirtualBox"));
        assert!(is_vm_or_software_renderer_marker("VMware"));
        assert!(is_vm_or_software_renderer_marker("QEMU"));
        assert!(is_vm_or_software_renderer_marker(
            "llvmpipe (LLVM 19.1.7, 256 bits)"
        ));
        assert!(!is_vm_or_software_renderer_marker("AMD Radeon RX 7800 XT"));
    }

    #[test]
    fn test_detect_vm_or_software_from_inputs() {
        assert!(detect_vm_or_software_from(
            &["VirtualBox"],
            None,
            None,
            None,
            None
        ));
        assert!(detect_vm_or_software_from(&[], None, Some("1"), None, None));
        assert!(detect_vm_or_software_from(
            &[],
            None,
            None,
            Some("llvmpipe"),
            None
        ));
        assert!(detect_vm_or_software_from(
            &[],
            Some("BOOT_IMAGE=/vmlinuz quiet nomodeset"),
            None,
            None,
            None
        ));
        assert!(!detect_vm_or_software_from(
            &["Dell XPS 15"],
            Some("BOOT_IMAGE=/vmlinuz quiet"),
            Some("0"),
            Some("NVIDIA GeForce RTX 4060"),
            None
        ));
    }
}
