use smithay::{
    backend::renderer::{
        damage::{Error as OutputDamageTrackerError, OutputDamageTracker, RenderOutputResult},
        element::{
            surface::WaylandSurfaceRenderElement,
            utils::{
                ConstrainAlign, ConstrainScaleBehavior, CropRenderElement, RelocateRenderElement,
                RescaleRenderElement,
            },
            AsRenderElements, RenderElement, Wrap,
        },
        Color32F, ImportAll, ImportMem, Renderer,
    },
    desktop::{
        layer_map_for_output,
        space::{constrain_space_element, ConstrainBehavior, ConstrainReference, Space, SpaceRenderElements},
        LayerSurface,
    },
    output::Output,
    utils::{Logical, Point, Rectangle, Scale, Size},
    wayland::shell::wlr_layer::Layer,
};

#[cfg(feature = "debug")]
use crate::drawing::FpsElement;
use crate::{
    drawing::{PointerRenderElement, CLEAR_COLOR, CLEAR_COLOR_FULLSCREEN},
    shell::{FullscreenSurface, WindowElement, WindowRenderElement},
};

smithay::backend::renderer::element::render_elements! {
    pub CustomRenderElements<R> where
        R: ImportAll + ImportMem;
    Pointer=PointerRenderElement<R>,
    Surface=WaylandSurfaceRenderElement<R>,
    #[cfg(feature = "debug")]
    // Note: We would like to borrow this element instead, but that would introduce
    // a feature-dependent lifetime, which introduces a lot more feature bounds
    // as the whole type changes and we can't have an unused lifetime (for when "debug" is disabled)
    // in the declaration.
    Fps=FpsElement<R::TextureId>,
}

impl<R: Renderer> std::fmt::Debug for CustomRenderElements<R> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Pointer(arg0) => f.debug_tuple("Pointer").field(arg0).finish(),
            Self::Surface(arg0) => f.debug_tuple("Surface").field(arg0).finish(),
            #[cfg(feature = "debug")]
            Self::Fps(arg0) => f.debug_tuple("Fps").field(arg0).finish(),
            Self::_GenericCatcher(arg0) => f.debug_tuple("_GenericCatcher").field(arg0).finish(),
        }
    }
}

smithay::backend::renderer::element::render_elements! {
    pub OutputRenderElements<R, E> where R: ImportAll + ImportMem;
    Space=SpaceRenderElements<R, E>,
    Window=Wrap<E>,
    Custom=CustomRenderElements<R>,
    Preview=CropRenderElement<RelocateRenderElement<RescaleRenderElement<WindowRenderElement<R>>>>,
}

impl<R: Renderer + ImportAll + ImportMem, E: RenderElement<R> + std::fmt::Debug> std::fmt::Debug
    for OutputRenderElements<R, E>
{
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Space(arg0) => f.debug_tuple("Space").field(arg0).finish(),
            Self::Window(arg0) => f.debug_tuple("Window").field(arg0).finish(),
            Self::Custom(arg0) => f.debug_tuple("Custom").field(arg0).finish(),
            Self::Preview(arg0) => f.debug_tuple("Preview").field(arg0).finish(),
            Self::_GenericCatcher(arg0) => f.debug_tuple("_GenericCatcher").field(arg0).finish(),
        }
    }
}

/// A window the workspace overview draws small, and the rectangle (logical pixels of its
/// output) its picture is fitted into.
pub type Thumbnail = (WindowElement, Rectangle<i32, Logical>);

/// The overview's thumbnails: each window's picture fitted into its rectangle, centred.
pub fn thumbnail_elements<R, C>(renderer: &mut R, thumbnails: &[Thumbnail], scale: f64) -> Vec<C>
where
    R: Renderer + ImportAll + ImportMem,
    R::TextureId: Clone + Send + 'static,
    C: From<CropRenderElement<RelocateRenderElement<RescaleRenderElement<WindowRenderElement<R>>>>>,
{
    let behavior = ConstrainBehavior {
        reference: ConstrainReference::Geometry,
        behavior: ConstrainScaleBehavior::Fit,
        align: ConstrainAlign::CENTER,
    };
    let mut elements = Vec::new();
    for (window, rectangle) in thumbnails {
        elements.extend(constrain_space_element(
            renderer,
            window,
            rectangle.loc,
            1.0,
            scale,
            *rectangle,
            behavior,
        ));
    }
    elements
}

/// The shell's surfaces on `layer`, from the top down, with where they are on the output.
pub fn layer_surfaces(output: &Output, layer: Layer) -> Vec<(Rectangle<i32, Logical>, LayerSurface)> {
    let map = layer_map_for_output(output);
    map.layers_on(layer)
        .rev()
        .filter_map(|surface| Some((map.layer_geometry(surface)?, surface.clone())))
        .collect()
}

/// What a locked session shows on an output: the lock screen's surfaces (the overlay and the
/// top layers) and the wallpaper (the bottom and background layers); no window.
fn locked_elements<R>(
    output: &Output,
    custom_elements: impl IntoIterator<Item = CustomRenderElements<R>>,
    renderer: &mut R,
) -> Vec<OutputRenderElements<R, WindowRenderElement<R>>>
where
    R: Renderer + ImportAll + ImportMem,
    R::TextureId: Clone + Send + 'static,
{
    let scale = output.current_scale().fractional_scale();
    let mut elements: Vec<OutputRenderElements<R, WindowRenderElement<R>>> = custom_elements
        .into_iter()
        .map(OutputRenderElements::from)
        .collect();
    for layer in [Layer::Overlay, Layer::Top, Layer::Bottom, Layer::Background] {
        for (geometry, surface) in layer_surfaces(output, layer) {
            if matches!(layer, Layer::Overlay | Layer::Top) && !crate::lock::allowed(&surface) {
                continue;
            }
            elements.extend(
                AsRenderElements::<R>::render_elements::<WaylandSurfaceRenderElement<R>>(
                    &surface,
                    renderer,
                    geometry.loc.to_physical_precise_round(scale),
                    Scale::from(scale),
                    1.0,
                )
                .into_iter()
                .map(|element| OutputRenderElements::Custom(CustomRenderElements::Surface(element))),
            );
        }
    }
    elements
}

/// What the workspace overview shows on an output: the shell's popups (the overlay layer)
/// above the thumbnails, and the overview's own surface, the taskbar and the wallpaper
/// below them; no window where it is.
fn overview_elements<R>(
    output: &Output,
    custom_elements: impl IntoIterator<Item = CustomRenderElements<R>>,
    renderer: &mut R,
    thumbnails: &[Thumbnail],
) -> Vec<OutputRenderElements<R, WindowRenderElement<R>>>
where
    R: Renderer + ImportAll + ImportMem,
    R::TextureId: Clone + Send + 'static,
{
    let scale = output.current_scale().fractional_scale();
    let mut elements: Vec<OutputRenderElements<R, WindowRenderElement<R>>> = custom_elements
        .into_iter()
        .map(OutputRenderElements::from)
        .collect();
    let surfaces = |renderer: &mut R, layer: Layer, elements: &mut Vec<_>| {
        for (geometry, surface) in layer_surfaces(output, layer) {
            elements.extend(
                AsRenderElements::<R>::render_elements::<WaylandSurfaceRenderElement<R>>(
                    &surface,
                    renderer,
                    geometry.loc.to_physical_precise_round(scale),
                    Scale::from(scale),
                    1.0,
                )
                .into_iter()
                .map(|element| OutputRenderElements::Custom(CustomRenderElements::Surface(element))),
            );
        }
    };
    surfaces(renderer, Layer::Overlay, &mut elements);
    elements.extend(thumbnail_elements::<
        R,
        OutputRenderElements<R, WindowRenderElement<R>>,
    >(renderer, thumbnails, scale));
    for layer in [Layer::Top, Layer::Bottom, Layer::Background] {
        surfaces(renderer, layer, &mut elements);
    }
    elements
}

pub fn space_preview_elements<'a, R, C>(
    renderer: &'a mut R,
    space: &'a Space<WindowElement>,
    output: &'a Output,
) -> impl Iterator<Item = C> + 'a
where
    R: Renderer + ImportAll + ImportMem,
    R::TextureId: Clone + Send + 'static,
    C: From<CropRenderElement<RelocateRenderElement<RescaleRenderElement<WindowRenderElement<R>>>>> + 'a,
{
    let constrain_behavior = ConstrainBehavior {
        reference: ConstrainReference::BoundingBox,
        behavior: ConstrainScaleBehavior::Fit,
        align: ConstrainAlign::CENTER,
    };

    let preview_padding = 10;

    let elements_on_space = space.elements_for_output(output).count();
    let output_scale = output.current_scale().fractional_scale();
    let output_transform = output.current_transform();
    let output_size = output
        .current_mode()
        .map(|mode| {
            output_transform
                .transform_size(mode.size)
                .to_f64()
                .to_logical(output_scale)
        })
        .unwrap_or_default();

    let max_elements_per_row = 4;
    let elements_per_row = usize::min(elements_on_space, max_elements_per_row);
    let rows = f64::ceil(elements_on_space as f64 / elements_per_row as f64);

    let preview_size = Size::from((
        f64::round(output_size.w / elements_per_row as f64) as i32 - preview_padding * 2,
        f64::round(output_size.h / rows) as i32 - preview_padding * 2,
    ));

    space
        .elements_for_output(output)
        .enumerate()
        .flat_map(move |(element_index, window)| {
            let column = element_index % elements_per_row;
            let row = element_index / elements_per_row;
            let preview_location = Point::from((
                preview_padding + (preview_padding + preview_size.w) * column as i32,
                preview_padding + (preview_padding + preview_size.h) * row as i32,
            ));
            let constrain = Rectangle::new(preview_location, preview_size);
            constrain_space_element(
                renderer,
                window,
                preview_location,
                1.0,
                output_scale,
                constrain,
                constrain_behavior,
            )
        })
}

#[profiling::function]
pub fn output_elements<R>(
    output: &Output,
    space: &Space<WindowElement>,
    custom_elements: impl IntoIterator<Item = CustomRenderElements<R>>,
    renderer: &mut R,
    show_window_preview: bool,
    thumbnails: &[Thumbnail],
    locked: bool,
) -> (Vec<OutputRenderElements<R, WindowRenderElement<R>>>, Color32F)
where
    R: Renderer + ImportAll + ImportMem,
    R::TextureId: Clone + Send + 'static,
{
    if locked {
        return (locked_elements(output, custom_elements, renderer), CLEAR_COLOR);
    }
    if !thumbnails.is_empty() {
        return (
            overview_elements(output, custom_elements, renderer, thumbnails),
            CLEAR_COLOR,
        );
    }
    if let Some(window) = output
        .user_data()
        .get::<FullscreenSurface>()
        .and_then(|f| f.covering())
    {
        let scale = output.current_scale().fractional_scale().into();
        let window_render_elements: Vec<WindowRenderElement<R>> =
            AsRenderElements::<R>::render_elements(&window, renderer, (0, 0).into(), scale, 1.0);

        let elements = custom_elements
            .into_iter()
            .map(OutputRenderElements::from)
            .chain(
                window_render_elements
                    .into_iter()
                    .map(|e| OutputRenderElements::Window(Wrap::from(e))),
            )
            .collect::<Vec<_>>();
        (elements, CLEAR_COLOR_FULLSCREEN)
    } else {
        let mut output_render_elements = custom_elements
            .into_iter()
            .map(OutputRenderElements::from)
            .collect::<Vec<_>>();

        if show_window_preview && space.elements_for_output(output).count() > 0 {
            output_render_elements.extend(space_preview_elements(renderer, space, output));
        }

        let space_elements = smithay::desktop::space::space_render_elements::<_, WindowElement, _>(
            renderer,
            [space],
            output,
            1.0,
        )
        .expect("output without mode?");
        output_render_elements.extend(space_elements.into_iter().map(OutputRenderElements::Space));

        (output_render_elements, CLEAR_COLOR)
    }
}

#[cfg(any(feature = "headless", feature = "winit"))]
pub use gles::render_output_gles;

/// The OpenGL ES render path: the same content as [`output_elements`], with window
/// shadows, and shadows and blurred backdrops for the shell's glass rectangles.
#[cfg(any(feature = "headless", feature = "winit"))]
mod gles {
    use smithay::{
        backend::renderer::{
            damage::{Error as OutputDamageTrackerError, OutputDamageTracker, RenderOutputResult},
            element::{surface::WaylandSurfaceRenderElement, AsRenderElements, Wrap},
            gles::{GlesError, GlesRenderer, GlesTarget},
        },
        desktop::{space::Space, LayerSurface},
        output::Output,
        utils::{Logical, Point, Rectangle, Scale, Size},
        wayland::shell::wlr_layer::Layer,
    };

    use super::{layer_surfaces, thumbnail_elements, CustomRenderElements, Thumbnail};
    use crate::{
        drawing::{CLEAR_COLOR, CLEAR_COLOR_FULLSCREEN},
        effects::{BackdropElement, Effects, GlassMap, ShadowElement, ShadowSpec},
        shell::{FullscreenSurface, WindowElement, WindowRenderElement},
    };

    /// Corner radius of a window in logical pixels (design system: 16).
    const WINDOW_RADIUS: f32 = 16.0;

    smithay::backend::renderer::element::render_elements! {
        pub GlesOutputElements<=GlesRenderer>;
        Surface=WaylandSurfaceRenderElement<GlesRenderer>,
        Window=Wrap<WindowRenderElement<GlesRenderer>>,
        Custom=CustomRenderElements<GlesRenderer>,
        Shadow=ShadowElement,
        Backdrop=BackdropElement,
        Thumbnail=smithay::backend::renderer::element::utils::CropRenderElement<
            smithay::backend::renderer::element::utils::RelocateRenderElement<
                smithay::backend::renderer::element::utils::RescaleRenderElement<WindowRenderElement<GlesRenderer>>,
            >,
        >,
    }

    /// Windows from the top down, each with its shadow below it, then the layers below
    /// the windows. This is what glass blurs. In the workspace overview no window is drawn
    /// where it is.
    fn below_the_panels(
        output: &Output,
        space: &Space<WindowElement>,
        renderer: &mut GlesRenderer,
        effects: &mut Effects,
        lower: &[(Point<i32, Logical>, LayerSurface)],
        overview: bool,
    ) -> Vec<GlesOutputElements> {
        let scale = output.current_scale().fractional_scale();
        let origin = space
            .output_geometry(output)
            .map(|geometry| geometry.loc)
            .unwrap_or_default();
        let mut elements = Vec::new();
        let windows: Vec<WindowElement> = if overview {
            Vec::new()
        } else {
            space.elements_for_output(output).cloned().collect()
        };
        for window in windows.iter().rev() {
            let Some(location) = space.element_location(window) else {
                continue;
            };
            let geometry = smithay::desktop::space::SpaceElement::geometry(window);
            let render_location = location - geometry.loc - origin;
            elements.extend(
                AsRenderElements::<GlesRenderer>::render_elements::<WindowRenderElement<GlesRenderer>>(
                    window,
                    renderer,
                    render_location.to_physical_precise_round(scale),
                    Scale::from(scale),
                    1.0,
                )
                .into_iter()
                .map(|element| GlesOutputElements::Window(Wrap::from(element))),
            );
            let caster = Rectangle::new(location - origin, geometry.size);
            let key = format!("window:{}", window.id().unwrap_or(0));
            elements.push(GlesOutputElements::Shadow(effects.shadow_element(
                key,
                caster,
                WINDOW_RADIUS,
                ShadowSpec::WINDOW,
                scale,
            )));
        }
        for (location, surface) in lower {
            elements.extend(
                AsRenderElements::<GlesRenderer>::render_elements::<WaylandSurfaceRenderElement<GlesRenderer>>(
                    surface,
                    renderer,
                    location.to_physical_precise_round(scale),
                    Scale::from(scale),
                    1.0,
                )
                .into_iter()
                .map(GlesOutputElements::Surface),
            );
        }
        elements
    }

    #[allow(clippy::too_many_arguments)]
    pub fn render_output_gles<'d>(
        output: &Output,
        space: &Space<WindowElement>,
        custom_elements: Vec<CustomRenderElements<GlesRenderer>>,
        renderer: &mut GlesRenderer,
        framebuffer: &mut GlesTarget<'_>,
        damage_tracker: &'d mut OutputDamageTracker,
        age: usize,
        effects: &mut Effects,
        glass: &GlassMap,
        thumbnails: &[Thumbnail],
        locked: bool,
    ) -> Result<RenderOutputResult<'d>, OutputDamageTrackerError<GlesError>> {
        let scale = output.current_scale().fractional_scale();
        // Locked, no window is drawn and the overview is not either.
        let thumbnails: &[Thumbnail] = if locked { &[] } else { thumbnails };
        let overview = !thumbnails.is_empty() || locked;
        let mut elements: Vec<GlesOutputElements> = custom_elements
            .into_iter()
            .map(GlesOutputElements::Custom)
            .collect();

        if let Some(window) = output
            .user_data()
            .get::<FullscreenSurface>()
            .and_then(|fullscreen| fullscreen.covering())
            .filter(|_| !overview)
        {
            elements.extend(
                AsRenderElements::<GlesRenderer>::render_elements::<WindowRenderElement<GlesRenderer>>(
                    &window,
                    renderer,
                    (0, 0).into(),
                    Scale::from(scale),
                    1.0,
                )
                .into_iter()
                .map(|element| GlesOutputElements::Window(Wrap::from(element))),
            );
            return damage_tracker.render_output(
                renderer,
                framebuffer,
                age,
                &elements,
                CLEAR_COLOR_FULLSCREEN,
            );
        }

        // The shell's surfaces: those above the windows from the top down (the overlay
        // layer above the top layer), and those below.
        let upper: Vec<(Rectangle<i32, Logical>, LayerSurface)> = layer_surfaces(output, Layer::Overlay)
            .into_iter()
            .chain(layer_surfaces(output, Layer::Top))
            .filter(|(_, surface)| !locked || crate::lock::allowed(surface))
            .collect();
        let lower: Vec<(Point<i32, Logical>, LayerSurface)> = layer_surfaces(output, Layer::Bottom)
            .into_iter()
            .chain(layer_surfaces(output, Layer::Background))
            .map(|(geometry, surface)| (geometry.loc, surface))
            .collect();

        // Glass rectangles in output coordinates, by surface.
        let regions_of = |geometry: Rectangle<i32, Logical>, surface: &LayerSurface| {
            glass
                .get(surface.namespace())
                .map(|regions| {
                    regions
                        .iter()
                        .enumerate()
                        .filter_map(|(index, region)| {
                            let (x, y, w, h) = region.resolve(geometry.size.w, geometry.size.h)?;
                            let rectangle =
                                Rectangle::new(geometry.loc + Point::from((x, y)), Size::from((w, h)));
                            Some((
                                index,
                                rectangle,
                                f32::from(region.radius),
                                region.shadow,
                                region.blur,
                            ))
                        })
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default()
        };
        let any_glass = upper
            .iter()
            .any(|(geometry, surface)| !regions_of(*geometry, surface).is_empty());

        // What the glass blurs is rendered and blurred first.
        let blurred = any_glass && {
            let below = below_the_panels(output, space, renderer, effects, &lower, overview);
            effects.update_backdrop(renderer, output, &below, CLEAR_COLOR)
        };

        let mut live = Vec::new();
        // In the overview, the windows drawn small stand between the shell's popups and the
        // overview's own surface.
        let mut thumbnails_drawn = thumbnails.is_empty();
        for (geometry, surface) in &upper {
            if !thumbnails_drawn && surface.layer() != Layer::Overlay {
                elements.extend(thumbnail_elements::<GlesRenderer, GlesOutputElements>(
                    renderer, thumbnails, scale,
                ));
                thumbnails_drawn = true;
            }
            elements.extend(
                AsRenderElements::<GlesRenderer>::render_elements::<WaylandSurfaceRenderElement<GlesRenderer>>(
                    surface,
                    renderer,
                    geometry.loc.to_physical_precise_round(scale),
                    Scale::from(scale),
                    1.0,
                )
                .into_iter()
                .map(GlesOutputElements::Surface),
            );
            for (index, rectangle, radius, shadow, blur) in regions_of(*geometry, surface) {
                let key = format!("glass:{}:{}:{index}", output.name(), surface.namespace());
                if blurred {
                    if let Some(backdrop) = effects.backdrop_element(
                        renderer,
                        format!("{key}:blur"),
                        output,
                        rectangle,
                        radius,
                        blur,
                    ) {
                        elements.push(GlesOutputElements::Backdrop(backdrop));
                    }
                    live.push(format!("{key}:blur"));
                }
                if let Some(spec) = ShadowSpec::of(shadow) {
                    elements.push(GlesOutputElements::Shadow(effects.shadow_element(
                        format!("{key}:shadow"),
                        rectangle,
                        radius,
                        spec,
                        scale,
                    )));
                    live.push(format!("{key}:shadow"));
                }
            }
        }
        if !thumbnails_drawn {
            elements.extend(thumbnail_elements::<GlesRenderer, GlesOutputElements>(
                renderer, thumbnails, scale,
            ));
        }
        elements.extend(below_the_panels(
            output, space, renderer, effects, &lower, overview,
        ));

        // Elements of surfaces and windows that are gone are forgotten.
        let windows: Vec<String> = space
            .elements()
            .map(|window| format!("window:{}", window.id().unwrap_or(0)))
            .collect();
        let this_output = format!("glass:{}:", output.name());
        effects.retain(|key| {
            if key.starts_with("window:") {
                windows.iter().any(|window| window == key)
            } else if key.starts_with(&this_output) {
                live.iter().any(|name| name == key)
            } else {
                true
            }
        });

        damage_tracker.render_output(renderer, framebuffer, age, &elements, CLEAR_COLOR)
    }
}

#[allow(clippy::too_many_arguments)]
pub fn render_output<'a, 'd, R>(
    output: &'a Output,
    space: &'a Space<WindowElement>,
    custom_elements: impl IntoIterator<Item = CustomRenderElements<R>>,
    renderer: &'a mut R,
    framebuffer: &'a mut R::Framebuffer<'_>,
    damage_tracker: &'d mut OutputDamageTracker,
    age: usize,
    show_window_preview: bool,
    thumbnails: &[Thumbnail],
    locked: bool,
) -> Result<RenderOutputResult<'d>, OutputDamageTrackerError<R::Error>>
where
    R: Renderer + ImportAll + ImportMem,
    R::TextureId: Clone + Send + 'static,
{
    let (elements, clear_color) = output_elements(
        output,
        space,
        custom_elements,
        renderer,
        show_window_preview,
        thumbnails,
        locked,
    );
    damage_tracker.render_output(renderer, framebuffer, age, &elements, clear_color)
}
