use std::cell::Cell;
use std::io::Write as _;
use std::process::{Command, Stdio};

use anyhow::{ensure, Context as _};
use smithay::backend::renderer::vulkan::{VulkanPipeline, VulkanRenderer};

use super::vk;

/// niri's pipelines on a renderer: the built-in uber shader and the custom animation shaders.
#[derive(Debug)]
pub struct Shaders {
    pub quad: VulkanPipeline,
    pub custom_resize: Cell<Option<VulkanPipeline>>,
    pub custom_close: Cell<Option<VulkanPipeline>>,
    pub custom_open: Cell<Option<VulkanPipeline>>,
}

#[derive(Debug, Clone, Copy)]
pub enum ProgramType {
    Border,
    Shadow,
    Resize,
    Close,
    Open,
}

impl Shaders {
    pub fn get(renderer: &VulkanRenderer) -> &Self {
        renderer
            .user_data()
            .get()
            .expect("shaders::init() must be called when creating the renderer")
    }

    pub fn pipeline(&self, program: ProgramType) -> Option<VulkanPipeline> {
        match program {
            ProgramType::Border | ProgramType::Shadow => Some(self.quad),
            ProgramType::Resize => Some(self.custom_resize.get().unwrap_or(self.quad)),
            ProgramType::Close => self.custom_close.get(),
            ProgramType::Open => self.custom_open.get(),
        }
    }

    pub fn has(&self, program: ProgramType) -> bool {
        self.pipeline(program).is_some()
    }
}

pub fn init(renderer: &mut VulkanRenderer) {
    vk::init(renderer);
    let quad = vk::pipelines(renderer).quad;
    let shaders = Shaders {
        quad,
        custom_resize: Cell::new(None),
        custom_close: Cell::new(None),
        custom_open: Cell::new(None),
    };
    if !renderer.user_data().insert_if_missing(|| shaders) {
        error!("shaders were already compiled");
    }
}

/// Compiles a fragment shader to SPIR-V with glslangValidator.
fn compile_fragment(src: &str) -> anyhow::Result<Vec<u32>> {
    let dir = std::env::var_os("XDG_RUNTIME_DIR").unwrap_or_else(|| "/tmp".into());
    let out = std::path::Path::new(&dir).join(format!("niri-shader-{}.spv", std::process::id()));
    let mut child = Command::new(env!("NIRI_GLSLANG"))
        .args(["-V", "--stdin", "-S", "frag", "--target-env", "vulkan1.3", "-o"])
        .arg(&out)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .context("error spawning glslangValidator")?;
    child.stdin.take().unwrap().write_all(src.as_bytes())?;
    let output = child.wait_with_output()?;
    ensure!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stdout)
    );
    let bytes = std::fs::read(&out)?;
    let _ = std::fs::remove_file(&out);
    Ok(bytes
        .chunks_exact(4)
        .map(|word| u32::from_le_bytes(word.try_into().unwrap()))
        .collect())
}

fn compile_custom(
    renderer: &mut VulkanRenderer,
    src: &str,
    main: &str,
) -> anyhow::Result<VulkanPipeline> {
    let mut program = String::from(
        "#version 460\n#extension GL_EXT_nonuniform_qualifier : require\n",
    );
    program.push_str(include_str!("vk/color.glsl"));
    program.push_str(include_str!("vk/common.glsl"));
    program.push_str(include_str!("vk/custom_prelude.glsl"));
    program.push_str(src);
    program.push_str(&format!("\n#line 1 1\n#define NIRI_MAIN {main}\n"));
    program.push_str(include_str!("vk/custom_epilogue.glsl"));
    let fragment = compile_fragment(&program)?;
    let vertex = include_bytes!(concat!(env!("OUT_DIR"), "/niri.vert.spv"))
        .chunks_exact(4)
        .map(|word| u32::from_le_bytes(word.try_into().unwrap()))
        .collect::<Vec<_>>();
    Ok(renderer.create_pipeline(&vertex, &fragment, true)?)
}

const RESIZE_MAIN: &str = "niri_resize_main()";
const RESIZE_WRAPPER: &str = r#"
vec4 niri_resize_main() {
    vec3 coords_curr_geo = niri_input_to_curr_geo * vec3(niri_v_coords, 1.0);
    vec3 size_curr_geo = vec3(niri_curr_geo_size, 1.0);
    vec4 color = resize_color(coords_curr_geo, size_curr_geo);
    if (niri_clip_to_geometry == 1.0) {
        if (coords_curr_geo.x < 0.0 || 1.0 < coords_curr_geo.x
                || coords_curr_geo.y < 0.0 || 1.0 < coords_curr_geo.y) {
            color = vec4(0.0);
        } else {
            color = color * niri_rounding_alpha(coords_curr_geo.xy * size_curr_geo.xy, size_curr_geo.xy, niri_corner_radius);
        }
    }
    return color;
}
"#;

fn set_custom(
    renderer: &mut VulkanRenderer,
    src: Option<&str>,
    what: &str,
    main: &str,
    wrapper: &str,
    cell: fn(&Shaders) -> &Cell<Option<VulkanPipeline>>,
) {
    let pipeline = match src {
        Some(src) => match compile_custom(renderer, &format!("{src}\n{wrapper}"), main) {
            Ok(pipeline) => Some(pipeline),
            Err(err) => {
                warn!("error compiling custom {what} shader: {err:?}");
                return;
            }
        },
        None => None,
    };
    cell(Shaders::get(renderer)).set(pipeline);
}

pub fn set_custom_resize_program(renderer: &mut VulkanRenderer, src: Option<&str>) {
    set_custom(renderer, src, "resize", RESIZE_MAIN, RESIZE_WRAPPER, |s| &s.custom_resize);
}

pub fn set_custom_close_program(renderer: &mut VulkanRenderer, src: Option<&str>) {
    set_custom(
        renderer,
        src,
        "close",
        "close_color(niri_input_to_geo * vec3(niri_v_coords, 1.0), vec3(niri_geo_size, 1.0))",
        "",
        |s| &s.custom_close,
    );
}

pub fn set_custom_open_program(renderer: &mut VulkanRenderer, src: Option<&str>) {
    set_custom(
        renderer,
        src,
        "open",
        "open_color(niri_input_to_geo * vec3(niri_v_coords, 1.0), vec3(niri_geo_size, 1.0))",
        "",
        |s| &s.custom_open,
    );
}
