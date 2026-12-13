use std::path::PathBuf;
use std::process::Command;

fn main() {
    println!("cargo:rustc-check-cfg=cfg(have_libinput_plugin_system)");
    if pkg_config::Config::new()
        .atleast_version("1.30.0")
        .probe("libinput")
        .is_ok()
    {
        println!("cargo:rustc-cfg=have_libinput_plugin_system")
    }

    // glslangValidator for custom animation shaders at runtime.
    let glslang = std::env::var_os("PATH")
        .and_then(|paths| {
            std::env::split_paths(&paths)
                .map(|dir| dir.join("glslangValidator"))
                .find(|path| path.is_file())
        })
        .expect("glslangValidator must be in PATH");
    println!("cargo:rustc-env=NIRI_GLSLANG={}", glslang.display());

    // SPIR-V for the Vulkan renderer.
    let dir = PathBuf::from("src/render_helpers/shaders/vk");
    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap());
    println!("cargo:rerun-if-changed={}", dir.join("common.glsl").display());
    println!("cargo:rerun-if-changed={}", dir.join("color.glsl").display());
    for name in ["niri.vert", "niri.frag"] {
        let src = dir.join(name);
        println!("cargo:rerun-if-changed={}", src.display());
        let status = Command::new("glslangValidator")
            .args(["-V", "--target-env", "vulkan1.3", "-o"])
            .arg(out.join(format!("{name}.spv")))
            .arg(&src)
            .status()
            .expect("glslangValidator must be in PATH");
        assert!(status.success(), "compiling {name} failed");
    }
}
