//! What everything here that draws with OpenGL needs.

use std::ffi::{CStr, c_void};

use glow::HasContext;

/// How many textures one thing is drawn with at most.
pub(crate) const UNITS: usize = 5;

/// One triangle that covers the window.
const VERTEX: &str = "out vec2 uv;
void main() {
    uv = vec2(float((gl_VertexID << 1) & 2), float(gl_VertexID & 2));
    gl_Position = vec4(uv * 2.0 - 1.0, 0.0, 1.0);
}
";
/// Why something cannot be drawn with a shader.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// The version of OpenGL is too old.
    #[error("the shaders need OpenGL 3.3 or OpenGL ES 3.0, but there is {0}")]
    Version(String),
    /// The driver does not take a shader.
    #[error("the shader of {name} does not work: {log}")]
    Shader {
        /// What it is for.
        name: &'static str,
        /// What the driver says.
        log: String,
    },
    /// A theme's drawing is missing or broken.
    #[error("the drawing of {name} does not work: {reason}")]
    Drawing {
        /// What it is for.
        name: &'static str,
        /// What is wrong.
        reason: String,
    },
    /// OpenGL is out of something.
    #[error("OpenGL: {0}")]
    OpenGl(String),
}

/// Rows of pixels from the top left, without space between them.
#[derive(Clone, Copy, Debug)]
pub struct Picture<'a> {
    /// How many pixels a row has.
    pub width: u32,
    /// How many rows there are.
    pub height: u32,
    /// Three bytes for each pixel, or four with premultiplied alpha.
    pub bytes: &'a [u8],
}

/// A box in logical pixels, from the top left of the window.
#[derive(Clone, Copy, Debug, Default)]
pub struct Shape {
    /// From the left.
    pub x: f32,
    /// From the top.
    pub y: f32,
    /// Its width.
    pub width: f32,
    /// Its height; 0 for no box.
    pub height: f32,
}

/// Finds OpenGL, and the first lines of every shader for it. `load` finds its functions.
///
/// # Safety
///
/// `load` has to return the functions of the current OpenGL context, or null.
pub(crate) unsafe fn open(
    load: impl FnMut(&CStr) -> *const c_void,
) -> Result<(glow::Context, &'static str), Error> {
    // SAFETY: the context is current and `load` is right, as the caller promises.
    unsafe {
        let gl = glow::Context::from_loader_function_cstr(load);
        let version = gl.version();
        let header = match (version.is_embedded, (version.major, version.minor)) {
            (true, (3.., _)) => {
                "#version 300 es\nprecision highp float;\nprecision highp sampler2D;\n"
            }
            (false, (3, 3..) | (4.., _)) => "#version 330\n",
            _ => return Err(Error::Version(gl.get_parameter_string(glow::VERSION))),
        };
        Ok((gl, header))
    }
}

/// Compiles the shader called `name`, whose source is in these `parts`.
///
/// # Safety
///
/// The context has to be current.
pub(crate) unsafe fn compile(
    gl: &glow::Context,
    header: &str,
    name: &'static str,
    parts: [&str; 2],
) -> Result<glow::Program, Error> {
    let failed = |log| Error::Shader { name, log };
    // SAFETY: the context is current, as the caller promises.
    unsafe {
        let program = gl.create_program().map_err(Error::OpenGl)?;
        let mut error = None;
        for (kind, parts) in [
            (glow::VERTEX_SHADER, [VERTEX, ""]),
            (glow::FRAGMENT_SHADER, parts),
        ] {
            let shader = gl.create_shader(kind).map_err(Error::OpenGl)?;
            gl.shader_source(shader, &format!("{header}{}", parts.concat()));
            gl.compile_shader(shader);
            if !gl.get_shader_compile_status(shader) {
                error.get_or_insert(gl.get_shader_info_log(shader));
            }
            gl.attach_shader(program, shader);
            // It goes with the program.
            gl.delete_shader(shader);
        }
        if error.is_none() {
            gl.link_program(program);
            if !gl.get_program_link_status(program) {
                error = Some(gl.get_program_info_log(program));
            }
        }
        match error {
            Some(log) => {
                gl.delete_program(program);
                Err(failed(log))
            }
            None => Ok(program),
        }
    }
}

/// Makes a texture of `picture`.
///
/// # Safety
///
/// The context has to be current.
pub(crate) unsafe fn texture(gl: &glow::Context, picture: Picture) -> Result<glow::Texture, Error> {
    let Picture {
        width,
        height,
        bytes,
    } = picture;
    let pixels = width as usize * height as usize;
    let (stored, format) = match bytes.len() {
        length if length == pixels * 3 => (glow::RGB8, glow::RGB),
        length if length == pixels * 4 => (glow::RGBA8, glow::RGBA),
        length => {
            let message = format!("{length} bytes for {width} x {height} pixels");
            return Err(Error::OpenGl(message));
        }
    };
    // SAFETY: the context is current, as the caller promises, and there are as many bytes
    // as OpenGL reads.
    unsafe {
        let before = gl.get_parameter_texture(glow::TEXTURE_BINDING_2D);
        let alignment = gl.get_parameter_i32(glow::UNPACK_ALIGNMENT);
        let texture = gl.create_texture().map_err(Error::OpenGl)?;
        gl.bind_texture(glow::TEXTURE_2D, Some(texture));
        gl.pixel_store_i32(glow::UNPACK_ALIGNMENT, 1);
        gl.tex_image_2d(
            glow::TEXTURE_2D,
            0,
            stored as i32,
            width as i32,
            height as i32,
            0,
            format,
            glow::UNSIGNED_BYTE,
            glow::PixelUnpackData::Slice(Some(bytes)),
        );
        for (name, value) in [
            (glow::TEXTURE_MIN_FILTER, glow::LINEAR),
            (glow::TEXTURE_MAG_FILTER, glow::LINEAR),
            (glow::TEXTURE_WRAP_S, glow::CLAMP_TO_EDGE),
            (glow::TEXTURE_WRAP_T, glow::CLAMP_TO_EDGE),
        ] {
            gl.tex_parameter_i32(glow::TEXTURE_2D, name, value as i32);
        }
        gl.pixel_store_i32(glow::UNPACK_ALIGNMENT, alignment);
        gl.bind_texture(glow::TEXTURE_2D, before);
        Ok(texture)
    }
}

/// What would keep the triangle from covering everything.
const SWITCHES: [u32; 5] = [
    glow::BLEND,
    glow::SCISSOR_TEST,
    glow::STENCIL_TEST,
    glow::CULL_FACE,
    glow::DEPTH_TEST,
];

/// The state of OpenGL that drawing changes, which is that of another renderer.
pub(crate) struct State {
    program: Option<glow::Program>,
    vertices: Option<glow::VertexArray>,
    unit: u32,
    textures: [Option<glow::Texture>; UNITS],
    viewport: [i32; 4],
    switches: [bool; SWITCHES.len()],
}

impl State {
    /// Notes the state and turns off [`SWITCHES`].
    ///
    /// # Safety
    ///
    /// The context has to be current.
    pub(crate) unsafe fn save(gl: &glow::Context) -> Self {
        // SAFETY: the context is current, as the caller promises.
        unsafe {
            let unit = gl.get_parameter_i32(glow::ACTIVE_TEXTURE) as u32;
            let mut textures = [None; UNITS];
            for (unit, texture) in textures.iter_mut().enumerate() {
                gl.active_texture(glow::TEXTURE0 + unit as u32);
                *texture = gl.get_parameter_texture(glow::TEXTURE_BINDING_2D);
            }
            let mut viewport = [0; 4];
            gl.get_parameter_i32_slice(glow::VIEWPORT, &mut viewport);
            let switches = SWITCHES.map(|switch| gl.is_enabled(switch));
            SWITCHES.into_iter().for_each(|switch| gl.disable(switch));
            Self {
                program: gl.get_parameter_program(glow::CURRENT_PROGRAM),
                vertices: gl.get_parameter_vertex_array(glow::VERTEX_ARRAY_BINDING),
                unit,
                textures,
                viewport,
                switches,
            }
        }
    }

    /// Puts everything back.
    ///
    /// # Safety
    ///
    /// The context has to be the one it was saved from, and current.
    pub(crate) unsafe fn restore(self, gl: &glow::Context) {
        // SAFETY: the context is current, as the caller promises.
        unsafe {
            for (unit, texture) in self.textures.into_iter().enumerate() {
                gl.active_texture(glow::TEXTURE0 + unit as u32);
                gl.bind_texture(glow::TEXTURE_2D, texture);
            }
            gl.active_texture(self.unit);
            for (switch, on) in SWITCHES.into_iter().zip(self.switches) {
                if on {
                    gl.enable(switch);
                }
            }
            let [x, y, width, height] = self.viewport;
            gl.viewport(x, y, width, height);
            gl.use_program(self.program);
            gl.bind_vertex_array(self.vertices);
        }
    }
}
