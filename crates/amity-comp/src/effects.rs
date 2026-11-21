//! Shadows and glass.
//!
//! *Shadow:* a soft dark shape under a window or a shell panel.
//!
//! *Glass:* the shell marks rectangles of its surfaces as glass (`ShellMessage::Glass`).
//! Behind such a rectangle the compositor shows a blurred copy of what lies below, so
//! that the surface's own translucent fill reads as frosted glass (design system 5.2).
//!
//! Each frame the content below the shell's panels is rendered into a texture. Each glass
//! rectangle takes its own part of that texture, scales it down, blurs it and draws it
//! clipped to its rounded corners. Like a browser's backdrop blur, a rectangle only sees
//! what is directly behind it: brightness next to it does not bleed in. The work is
//! redone only when something below changed.
//!
//! OpenGL ES only. The DRM backend's multi-GPU renderer does not use this yet.

use std::collections::HashMap;

use amity_ipc::{GlassBlur, GlassRegion, GlassShadow};
use smithay::{
    backend::{
        allocator::Fourcc,
        renderer::{
            damage::OutputDamageTracker,
            element::{Element, Id, Kind, RenderElement},
            gles::{
                GlesError, GlesFrame, GlesPixelProgram, GlesRenderer, GlesTexProgram, GlesTexture, Uniform,
                UniformName, UniformType,
            },
            utils::CommitCounter,
            Bind, Color32F, Frame, Offscreen, Renderer, TextureFilter,
        },
    },
    output::Output,
    utils::{Buffer, Logical, Physical, Point, Rectangle, Scale, Size, Transform},
};

/// A shadow below an element: vertical offset and blur in logical pixels, and opacity.
/// Values from the design system (docs/design/system.md 5.1).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ShadowSpec {
    pub offset_y: f32,
    pub blur: f32,
    pub opacity: f32,
}

impl ShadowSpec {
    /// Fitted on the wallpaper around the windows of screenshots 07 and 17: a Gaussian
    /// of 48 px (the blur is twice that), 36 px down, 60 %.
    pub const WINDOW: ShadowSpec = ShadowSpec {
        offset_y: 36.0,
        blur: 96.0,
        opacity: 0.60,
    };
    pub const OVERLAY: ShadowSpec = ShadowSpec {
        offset_y: 20.0,
        blur: 56.0,
        opacity: 0.50,
    };
    /// Fitted on the wallpaper around the taskbar and the notification of screenshot
    /// 01: a Gaussian of 24 px, 12 px down, 50 %.
    pub const TOAST: ShadowSpec = ShadowSpec {
        offset_y: 12.0,
        blur: 48.0,
        opacity: 0.50,
    };

    pub fn of(shadow: GlassShadow) -> Option<ShadowSpec> {
        match shadow {
            GlassShadow::None => None,
            GlassShadow::Toast => Some(ShadowSpec::TOAST),
            GlassShadow::Overlay => Some(ShadowSpec::OVERLAY),
        }
    }

    /// How far the shadow reaches beyond the element that casts it.
    pub fn reach(self) -> f32 {
        self.blur * 1.5 + self.offset_y.abs()
    }
}

/// Blur behind glass in logical pixels (the standard deviation of the Gaussian).
pub const GLASS_BLUR_SIGMA: f32 = 16.0;
/// Colour saturation of the blurred backdrop. The references' glass is more colourful
/// than a plain blur of the wallpaper under a 74 % tint: fitted on screenshot 01.
pub const GLASS_SATURATION: f32 = 1.4;
/// Blur of the scrim behind dialogs and the launcher: the desktop is no longer
/// recognisable (screenshots 02 and 14).
pub const SCRIM_BLUR_SIGMA: f32 = 48.0;
/// Fitted on the backdrops of screenshots 02 and 14 (1.2 and 1.0).
pub const SCRIM_SATURATION: f32 = 1.1;

/// The standard deviation and the saturation of a kind of blur.
pub fn blur_of(kind: GlassBlur) -> (f32, f32) {
    match kind {
        GlassBlur::Panel => (GLASS_BLUR_SIGMA, GLASS_SATURATION),
        GlassBlur::Scrim => (SCRIM_BLUR_SIGMA, SCRIM_SATURATION),
    }
}

const SHADOW_SHADER: &str = r#"
precision highp float;
uniform float alpha;
uniform vec2 size;
varying vec2 v_coords;
uniform vec4 box;
uniform vec4 hole;
uniform float corner;
uniform float sigma;
uniform float strength;

float rounded(vec2 p, vec2 half_size, float r) {
    vec2 q = abs(p) - half_size + vec2(r);
    return length(max(q, 0.0)) + min(max(q.x, q.y), 0.0) - r;
}

void main() {
    vec2 p = v_coords * size;
    float d = rounded(p - (box.xy + box.zw * 0.5), box.zw * 0.5, corner);
    // The integral of a Gaussian, approximated by a logistic curve.
    float shade = 1.0 / (1.0 + exp(1.701 * d / sigma));
    // Nothing is drawn under the element itself: it may be translucent.
    float outside = clamp(rounded(p - (hole.xy + hole.zw * 0.5), hole.zw * 0.5, corner) + 0.5, 0.0, 1.0);
    gl_FragColor = vec4(0.0, 0.0, 0.0, 1.0) * (shade * outside * strength * alpha);
}
"#;

const BACKDROP_SHADER: &str = r#"#version 100
//_DEFINES_
#if defined(EXTERNAL)
#extension GL_OES_EGL_image_external : require
#endif
precision highp float;
#if defined(EXTERNAL)
uniform samplerExternalOES tex;
#else
uniform sampler2D tex;
#endif
uniform float alpha;
varying vec2 v_coords;
#if defined(DEBUG_FLAGS)
uniform float tint;
#endif
uniform vec4 crop;
uniform vec2 extent;
uniform float corner;
uniform float saturation;

float rounded(vec2 p, vec2 half_size, float r) {
    vec2 q = abs(p) - half_size + vec2(r);
    return length(max(q, 0.0)) + min(max(q.x, q.y), 0.0) - r;
}

void main() {
    vec3 sampled = texture2D(tex, v_coords).rgb;
    float grey = dot(sampled, vec3(0.213, 0.715, 0.072));
    vec4 color = vec4(clamp(mix(vec3(grey), sampled, saturation), 0.0, 1.0), 1.0);
    vec2 p = (v_coords - crop.xy) / (crop.zw - crop.xy) * extent - extent * 0.5;
    float cover = 1.0 - clamp(rounded(p, extent * 0.5, corner) + 0.5, 0.0, 1.0);
    gl_FragColor = color * (cover * alpha);
}
"#;

/// A Gaussian blur along one axis. Each pair of neighbouring texels is read with one
/// linearly filtered sample, so a wide kernel needs few texture reads.
fn blur_shader(sigma: f32) -> String {
    let radius = (sigma * 3.0).ceil() as i32;
    let weight = |x: i32| (-((x * x) as f32) / (2.0 * sigma * sigma)).exp();
    let total: f32 = (-radius..=radius).map(weight).sum();
    let mut taps = format!(
        "    vec4 sum = texture2D(tex, clamp(v_coords, bounds.xy, bounds.zw)) * {:.8};\n",
        weight(0) / total
    );
    let mut x = 1;
    while x <= radius {
        let (a, b) = (
            weight(x) / total,
            if x + 1 <= radius {
                weight(x + 1) / total
            } else {
                0.0
            },
        );
        let offset = (x as f32 * a + (x + 1) as f32 * b) / (a + b);
        for sign in ["+", "-"] {
            taps.push_str(&format!(
                "    sum += texture2D(tex, clamp(v_coords {sign} step * {offset:.8}, bounds.xy, bounds.zw)) * {:.8};\n",
                a + b
            ));
        }
        x += 2;
    }
    format!(
        r#"#version 100
//_DEFINES_
#if defined(EXTERNAL)
#extension GL_OES_EGL_image_external : require
#endif
precision highp float;
#if defined(EXTERNAL)
uniform samplerExternalOES tex;
#else
uniform sampler2D tex;
#endif
uniform float alpha;
varying vec2 v_coords;
#if defined(DEBUG_FLAGS)
uniform float tint;
#endif
uniform vec2 step;
uniform vec4 bounds;

void main() {{
{taps}    gl_FragColor = vec4(sum.rgb, 1.0) * alpha;
}}
"#
    )
}

/// What lies below the glass on one output, rendered into a texture.
struct Backdrop {
    size: Size<i32, Physical>,
    scene: GlesTexture,
    tracker: OutputDamageTracker,
    /// Counts the changes of the scene texture.
    version: usize,
    valid: bool,
}

/// The blurred part of the scene behind one glass rectangle.
struct RegionBlur {
    rectangle: Rectangle<i32, Physical>,
    /// Scaled-down copies, each half the size of the one before; the last is blurred.
    steps: Vec<(GlesTexture, Size<i32, Physical>)>,
    scratch: GlesTexture,
    /// The scene version this was computed from.
    scene_version: usize,
    commit: CommitCounter,
}

/// Identity and change counter of an effect element, so that an unchanged shadow or
/// glass rectangle causes no redraw.
struct Slot {
    id: Id,
    commit: CommitCounter,
    parameters: Vec<i32>,
}

pub struct Effects {
    shadow: GlesPixelProgram,
    backdrop: GlesTexProgram,
    blur: GlesTexProgram,
    backdrops: HashMap<String, Backdrop>,
    blurs: HashMap<String, RegionBlur>,
    slots: HashMap<String, Slot>,
}

/// Standard deviation of the blur pass in texels of the smallest copy.
const BLUR_PASS_SIGMA: f32 = 4.0;

impl Effects {
    pub fn new(renderer: &mut GlesRenderer) -> Result<Self, GlesError> {
        let shadow = renderer.compile_custom_pixel_shader(
            SHADOW_SHADER,
            &[
                UniformName::new("box", UniformType::_4f),
                UniformName::new("hole", UniformType::_4f),
                UniformName::new("corner", UniformType::_1f),
                UniformName::new("sigma", UniformType::_1f),
                UniformName::new("strength", UniformType::_1f),
            ],
        )?;
        let backdrop = renderer.compile_custom_texture_shader(
            BACKDROP_SHADER,
            &[
                UniformName::new("crop", UniformType::_4f),
                UniformName::new("extent", UniformType::_2f),
                UniformName::new("corner", UniformType::_1f),
                UniformName::new("saturation", UniformType::_1f),
            ],
        )?;
        let blur = renderer.compile_custom_texture_shader(
            blur_shader(BLUR_PASS_SIGMA),
            &[
                UniformName::new("step", UniformType::_2f),
                UniformName::new("bounds", UniformType::_4f),
            ],
        )?;
        Ok(Effects {
            shadow,
            backdrop,
            blur,
            backdrops: HashMap::new(),
            blurs: HashMap::new(),
            slots: HashMap::new(),
        })
    }

    fn slot(&mut self, key: String, parameters: Vec<i32>) -> (Id, CommitCounter) {
        let slot = self.slots.entry(key).or_insert_with(|| Slot {
            id: Id::new(),
            commit: CommitCounter::default(),
            parameters: Vec::new(),
        });
        if slot.parameters != parameters {
            slot.parameters = parameters;
            slot.commit.increment();
        }
        (slot.id.clone(), slot.commit)
    }

    /// Forgets the elements whose key does not start with one of `prefixes`.
    pub fn retain(&mut self, keep: impl Fn(&str) -> bool) {
        self.slots.retain(|key, _| keep(key));
        self.blurs.retain(|key, _| keep(key));
    }

    /// A shadow under the rectangle `caster` (logical, output coordinates) with corners
    /// of `corner` logical pixels. `key` names the caster across frames.
    pub fn shadow_element(
        &mut self,
        key: String,
        caster: Rectangle<i32, Logical>,
        corner: f32,
        spec: ShadowSpec,
        scale: f64,
    ) -> ShadowElement {
        let reach = spec.reach().ceil() as i32;
        let area = Rectangle::new(
            Point::from((caster.loc.x - reach, caster.loc.y - reach)),
            Size::from((caster.size.w + 2 * reach, caster.size.h + 2 * reach)),
        );
        let parameters = vec![
            caster.loc.x,
            caster.loc.y,
            caster.size.w,
            caster.size.h,
            (corner * 100.0) as i32,
            (spec.offset_y * 100.0) as i32,
            (spec.blur * 100.0) as i32,
            (spec.opacity * 1000.0) as i32,
            (scale * 1000.0) as i32,
        ];
        let (id, commit) = self.slot(key, parameters);
        let s = scale as f32;
        let (reach, w, h) = (
            reach as f32 * s,
            caster.size.w as f32 * s,
            caster.size.h as f32 * s,
        );
        ShadowElement {
            id,
            commit,
            area,
            physical: area.to_physical_precise_round::<_, i32>(scale).size,
            program: self.shadow.clone(),
            uniforms: vec![
                Uniform::new("box", [reach, reach + spec.offset_y * s, w, h]),
                Uniform::new("hole", [reach, reach, w, h]),
                Uniform::new("corner", corner * s),
                Uniform::new("sigma", spec.blur * s / 2.0),
                Uniform::new("strength", spec.opacity),
            ],
        }
    }

    /// Renders `elements` (what lies below the glass) for `output` into the scene
    /// texture. Returns false when that failed.
    pub fn update_backdrop<E>(
        &mut self,
        renderer: &mut GlesRenderer,
        output: &Output,
        elements: &[E],
        clear_color: Color32F,
    ) -> bool
    where
        E: RenderElement<GlesRenderer>,
    {
        let Some(mode) = output.current_mode() else {
            return false;
        };
        let size = output.current_transform().transform_size(mode.size);
        match self.render_scene(renderer, output, size, elements, clear_color) {
            Ok(()) => true,
            Err(err) => {
                tracing::warn!(%err, "glass backdrop failed");
                self.backdrops.remove(&output.name());
                false
            }
        }
    }

    fn render_scene<E>(
        &mut self,
        renderer: &mut GlesRenderer,
        output: &Output,
        size: Size<i32, Physical>,
        elements: &[E],
        clear_color: Color32F,
    ) -> Result<(), GlesError>
    where
        E: RenderElement<GlesRenderer>,
    {
        let name = output.name();
        if self
            .backdrops
            .get(&name)
            .is_some_and(|backdrop| backdrop.size != size)
        {
            self.backdrops.remove(&name);
        }
        if !self.backdrops.contains_key(&name) {
            let scene: GlesTexture = renderer.create_buffer(Fourcc::Abgr8888, (size.w, size.h).into())?;
            self.backdrops.insert(
                name.clone(),
                Backdrop {
                    size,
                    scene,
                    tracker: OutputDamageTracker::from_output(output),
                    version: 0,
                    valid: false,
                },
            );
        }
        let backdrop = self.backdrops.get_mut(&name).expect("inserted above");
        let mut target = renderer.bind(&mut backdrop.scene)?;
        let age = if backdrop.valid { 1 } else { 0 };
        // Unchanged content costs nothing: the tracker reports no damage.
        let changed = match backdrop
            .tracker
            .render_output(renderer, &mut target, age, elements, clear_color)
        {
            Ok(result) => result.damage.is_some(),
            Err(smithay::backend::renderer::damage::Error::Rendering(err)) => return Err(err),
            Err(_) => false,
        };
        if changed || !backdrop.valid {
            backdrop.version = backdrop.version.wrapping_add(1);
            backdrop.valid = true;
        }
        Ok(())
    }

    /// The blurred backdrop behind one glass rectangle of `output`. `region` is in
    /// logical output coordinates. `None` when there is no scene to blur.
    pub fn backdrop_element(
        &mut self,
        renderer: &mut GlesRenderer,
        key: String,
        output: &Output,
        region: Rectangle<i32, Logical>,
        corner: f32,
        blur: GlassBlur,
    ) -> Option<BackdropElement> {
        let (sigma, saturation) = blur_of(blur);
        let scale = output.current_scale().fractional_scale();
        let rectangle: Rectangle<i32, Physical> = region.to_physical_precise_round(scale);
        if rectangle.size.w < 2 || rectangle.size.h < 2 {
            return None;
        }
        let backdrop = self
            .backdrops
            .get(&output.name())
            .filter(|backdrop| backdrop.valid)?;
        let (scene, scene_version) = (backdrop.scene.clone(), backdrop.version);

        if let Err(err) = self.blur_region(renderer, &key, &scene, scene_version, rectangle, scale, sigma) {
            tracing::warn!(%err, "glass blur failed");
            self.blurs.remove(&key);
            return None;
        }
        let blur = self.blurs.get(&key)?;
        let (texture, small) = blur.steps.last()?;
        let (texture, small, blur_commit) = (texture.clone(), *small, blur.commit);
        let parameters = vec![
            region.loc.x,
            region.loc.y,
            region.size.w,
            region.size.h,
            (corner * 100.0) as i32,
        ];
        let (id, commit) = self.slot(key, parameters);
        Some(BackdropElement {
            id,
            // Redrawn when the rectangle or the blurred content changes.
            commit: CommitCounter::from(commit_number(commit).wrapping_add(commit_number(blur_commit))),
            region,
            source: Rectangle::from_size(Size::from((f64::from(small.w), f64::from(small.h)))),
            texture,
            program: self.backdrop.clone(),
            uniforms: vec![
                Uniform::new("crop", [0.0, 0.0, 1.0, 1.0]),
                Uniform::new("extent", [rectangle.size.w as f32, rectangle.size.h as f32]),
                Uniform::new("corner", corner * scale as f32),
                Uniform::new("saturation", saturation),
            ],
        })
    }

    /// Brings the blurred copy for one rectangle up to date with the scene.
    fn blur_region(
        &mut self,
        renderer: &mut GlesRenderer,
        key: &str,
        scene: &GlesTexture,
        scene_version: usize,
        rectangle: Rectangle<i32, Physical>,
        scale: f64,
        sigma: f32,
    ) -> Result<(), GlesError> {
        if self
            .blurs
            .get(key)
            .is_some_and(|blur| blur.rectangle.size != rectangle.size)
        {
            self.blurs.remove(key);
        }
        if !self.blurs.contains_key(key) {
            // Halve until one texel of the smallest copy spans the blur the design asks
            // for, divided by what the two blur passes add.
            let wanted = f64::from(sigma) * scale / f64::from(BLUR_PASS_SIGMA) / std::f64::consts::SQRT_2;
            let halvings = wanted.max(1.0).log2().round().clamp(1.0, 5.0) as u32;
            let mut steps = Vec::new();
            let mut step_size = rectangle.size;
            for _ in 0..halvings {
                step_size = Size::from(((step_size.w / 2).max(2), (step_size.h / 2).max(2)));
                let texture: GlesTexture =
                    renderer.create_buffer(Fourcc::Abgr8888, (step_size.w, step_size.h).into())?;
                steps.push((texture, step_size));
            }
            let scratch: GlesTexture =
                renderer.create_buffer(Fourcc::Abgr8888, (step_size.w, step_size.h).into())?;
            self.blurs.insert(
                key.to_owned(),
                RegionBlur {
                    rectangle,
                    steps,
                    scratch,
                    scene_version: scene_version.wrapping_sub(1),
                    commit: CommitCounter::default(),
                },
            );
        }
        let blur = self.blurs.get_mut(key).expect("inserted above");
        if blur.scene_version == scene_version && blur.rectangle == rectangle {
            return Ok(());
        }

        renderer.downscale_filter(TextureFilter::Linear)?;
        renderer.upscale_filter(TextureFilter::Linear)?;

        // Halve repeatedly: each step is a proper average of four texels.
        let mut source = scene.clone();
        let mut source_rectangle = Rectangle::new(
            Point::from((f64::from(rectangle.loc.x), f64::from(rectangle.loc.y))),
            Size::from((f64::from(rectangle.size.w), f64::from(rectangle.size.h))),
        );
        for (texture, step_size) in blur.steps.iter_mut() {
            draw_pass(
                renderer,
                &source,
                source_rectangle,
                texture,
                *step_size,
                None,
                &[],
            )?;
            source = texture.clone();
            source_rectangle =
                Rectangle::from_size(Size::from((f64::from(step_size.w), f64::from(step_size.h))));
        }

        // Blur the smallest copy, twice along each axis. Reads beyond the edge repeat
        // the edge: only what is behind the rectangle counts.
        let (smallest, small_size) = blur.steps.last_mut().expect("at least one step");
        let (w, h) = (small_size.w as f32, small_size.h as f32);
        let whole = Rectangle::from_size(Size::from((f64::from(small_size.w), f64::from(small_size.h))));
        let bounds = Uniform::new("bounds", [0.5 / w, 0.5 / h, 1.0 - 0.5 / w, 1.0 - 0.5 / h]);
        for _ in 0..2 {
            draw_pass(
                renderer,
                smallest,
                whole,
                &mut blur.scratch,
                *small_size,
                Some(&self.blur),
                &[Uniform::new("step", [1.0 / w, 0.0]), bounds.clone()],
            )?;
            draw_pass(
                renderer,
                &blur.scratch,
                whole,
                smallest,
                *small_size,
                Some(&self.blur),
                &[Uniform::new("step", [0.0, 1.0 / h]), bounds.clone()],
            )?;
        }
        blur.scene_version = scene_version;
        blur.rectangle = rectangle;
        blur.commit.increment();
        Ok(())
    }
}

fn commit_number(counter: CommitCounter) -> usize {
    // CommitCounter has no accessor; its distance from the default counter is its value.
    counter.distance(Some(CommitCounter::default())).unwrap_or(0)
}

/// Draws the part `source_rectangle` of `source` over the whole of `target`, with an
/// optional shader.
fn draw_pass(
    renderer: &mut GlesRenderer,
    source: &GlesTexture,
    source_rectangle: Rectangle<f64, Buffer>,
    target: &mut GlesTexture,
    target_size: Size<i32, Physical>,
    program: Option<&GlesTexProgram>,
    uniforms: &[Uniform<'_>],
) -> Result<(), GlesError> {
    let mut bound = renderer.bind(target)?;
    let mut frame = renderer.render(&mut bound, target_size, Transform::Normal)?;
    let whole = Rectangle::from_size(target_size);
    frame.render_texture_from_to(
        source,
        source_rectangle,
        whole,
        &[whole],
        &[],
        Transform::Normal,
        1.0,
        program,
        uniforms,
    )?;
    let _ = frame.finish()?;
    Ok(())
}

/// A soft shadow. See [`Effects::shadow_element`].
#[derive(Debug, Clone)]
pub struct ShadowElement {
    id: Id,
    commit: CommitCounter,
    area: Rectangle<i32, Logical>,
    /// Size in physical pixels: the unit the shader works in.
    physical: Size<i32, Physical>,
    program: GlesPixelProgram,
    uniforms: Vec<Uniform<'static>>,
}

impl Element for ShadowElement {
    fn id(&self) -> &Id {
        &self.id
    }
    fn current_commit(&self) -> CommitCounter {
        self.commit
    }
    fn src(&self) -> Rectangle<f64, Buffer> {
        Rectangle::from_size(Size::from((
            f64::from(self.physical.w),
            f64::from(self.physical.h),
        )))
    }
    fn geometry(&self, scale: Scale<f64>) -> Rectangle<i32, Physical> {
        self.area.to_physical_precise_round(scale)
    }
    fn kind(&self) -> Kind {
        Kind::Unspecified
    }
}

impl RenderElement<GlesRenderer> for ShadowElement {
    fn draw(
        &self,
        frame: &mut GlesFrame<'_, '_>,
        src: Rectangle<f64, Buffer>,
        dst: Rectangle<i32, Physical>,
        damage: &[Rectangle<i32, Physical>],
        _opaque_regions: &[Rectangle<i32, Physical>],
    ) -> Result<(), GlesError> {
        frame.render_pixel_shader_to(
            &self.program,
            src,
            dst,
            Size::from((self.physical.w, self.physical.h)),
            Some(damage),
            1.0,
            &self.uniforms,
        )
    }
}

/// The blurred backdrop behind a glass rectangle. See [`Effects::backdrop_element`].
#[derive(Debug, Clone)]
pub struct BackdropElement {
    id: Id,
    commit: CommitCounter,
    region: Rectangle<i32, Logical>,
    source: Rectangle<f64, Buffer>,
    texture: GlesTexture,
    program: GlesTexProgram,
    uniforms: Vec<Uniform<'static>>,
}

impl Element for BackdropElement {
    fn id(&self) -> &Id {
        &self.id
    }
    fn current_commit(&self) -> CommitCounter {
        self.commit
    }
    fn src(&self) -> Rectangle<f64, Buffer> {
        self.source
    }
    fn geometry(&self, scale: Scale<f64>) -> Rectangle<i32, Physical> {
        self.region.to_physical_precise_round(scale)
    }
    fn kind(&self) -> Kind {
        Kind::Unspecified
    }
}

impl RenderElement<GlesRenderer> for BackdropElement {
    fn draw(
        &self,
        frame: &mut GlesFrame<'_, '_>,
        src: Rectangle<f64, Buffer>,
        dst: Rectangle<i32, Physical>,
        damage: &[Rectangle<i32, Physical>],
        _opaque_regions: &[Rectangle<i32, Physical>],
    ) -> Result<(), GlesError> {
        frame.render_texture_from_to(
            &self.texture,
            src,
            dst,
            damage,
            &[],
            Transform::Normal,
            1.0,
            Some(&self.program),
            &self.uniforms,
        )
    }
}

/// The glass rectangles of the shell's surfaces, by layer-shell namespace.
pub type GlassMap = HashMap<String, Vec<GlassRegion>>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_blur_kernel_sums_to_one() {
        let source = blur_shader(4.0);
        let weights: f32 = source
            .lines()
            .filter(|line| line.contains("texture2D"))
            .filter_map(|line| line.rsplit('*').next())
            .filter_map(|tail| tail.trim().trim_end_matches(';').parse::<f32>().ok())
            .sum();
        assert!((weights - 1.0).abs() < 1e-4, "{weights}");
        assert!(source.contains("//_DEFINES_"));
    }

    #[test]
    fn a_shadow_reaches_past_its_blur_and_offset() {
        assert!(ShadowSpec::WINDOW.reach() >= ShadowSpec::WINDOW.blur + ShadowSpec::WINDOW.offset_y);
        assert_eq!(ShadowSpec::of(GlassShadow::None), None);
        assert_eq!(ShadowSpec::of(GlassShadow::Toast), Some(ShadowSpec::TOAST));
    }
}
