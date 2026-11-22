//! Reading what an output shows back into memory, for screenshots and recordings (design
//! screenshot 26): the output's content (without the pointer) is drawn into a texture of
//! its size and copied out. The headless backend reads back the frame it drew instead.

use std::{
    fs::File,
    io::{self, BufWriter, Write},
    path::Path,
};

use smithay::{
    backend::{
        allocator::Fourcc,
        renderer::{
            damage::OutputDamageTracker, gles::GlesTexture, Bind, ExportMem, ImportAll, ImportMem, Offscreen,
            Renderer,
        },
    },
    desktop::space::Space,
    output::Output,
    utils::{Physical, Rectangle, Size, Transform},
};

use crate::{
    render::{output_elements, CustomRenderElements, Thumbnail},
    shell::WindowElement,
};

/// What `output` shows, drawn anew: its size in pixels and its pixels (RGBA, row by row).
pub fn read_back<R>(
    renderer: &mut R,
    output: &Output,
    space: &Space<WindowElement>,
    thumbnails: &[Thumbnail],
    locked: bool,
) -> Result<(Size<i32, Physical>, Vec<u8>), String>
where
    R: Renderer + ImportAll + ImportMem + Offscreen<GlesTexture> + Bind<GlesTexture> + ExportMem,
    R::TextureId: Clone + Send + 'static,
{
    let mode = output.current_mode().ok_or("the output has no mode")?;
    let size = output.current_transform().transform_size(mode.size);
    let scale = output.current_scale().fractional_scale();
    let (elements, clear) = output_elements(
        output,
        space,
        Vec::<CustomRenderElements<R>>::new(),
        renderer,
        false,
        thumbnails,
        locked,
    );
    let buffer = Size::from((size.w, size.h));
    let mut texture: GlesTexture = renderer
        .create_buffer(Fourcc::Abgr8888, buffer)
        .map_err(|error| format!("no texture to draw into: {error:?}"))?;
    let mut target = renderer
        .bind(&mut texture)
        .map_err(|error| format!("the texture cannot be drawn into: {error:?}"))?;
    let mut tracker = OutputDamageTracker::new(size, scale, Transform::Normal);
    tracker
        .render_output(renderer, &mut target, 0, &elements, clear)
        .map_err(|error| format!("the output could not be drawn: {error:?}"))?;
    let mapping = renderer
        .copy_framebuffer(&target, Rectangle::from_size(buffer), Fourcc::Abgr8888)
        .map_err(|error| format!("the frame could not be copied: {error:?}"))?;
    let pixels = renderer
        .map_texture(&mapping)
        .map_err(|error| format!("the frame could not be read: {error:?}"))?
        .to_vec();
    Ok((size, pixels))
}

/// Writes RGBA pixels as a binary PPM picture, through a file beside it.
pub fn write_ppm(path: &Path, size: Size<i32, Physical>, rgba: &[u8]) -> io::Result<()> {
    let temporary = path.with_extension("partial");
    let mut out = BufWriter::new(File::create(&temporary)?);
    write!(out, "P6\n{} {}\n255\n", size.w, size.h)?;
    for pixel in rgba.chunks_exact(4) {
        out.write_all(&pixel[..3])?;
    }
    out.flush()?;
    drop(out);
    std::fs::rename(temporary, path)
}
