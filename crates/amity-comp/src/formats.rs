//! Which buffer formats the compositor announces to clients, and in what order.
//!
//! A client's toolkit often takes the first format it is offered that it can draw to.
//! Vulkan's Wayland platform lists formats in the order the compositor announced them,
//! and the toolkit of the AmityOS shell and applications takes the first of those. If
//! that is a format with ten bits of colour, it has two bits of opacity: glass, scrims
//! and shadows then come out in four steps instead of 256 (seen on the launcher and the
//! power dialog: a shadow with a hard edge, a scrim a third too dark).
//!
//! Smithay keeps the shared-memory formats in a hash set, so their order differs from
//! run to run. The compositor therefore announces only formats that are safe to come
//! first, and puts those first where it can choose the order.

use smithay::{
    backend::allocator::{Format, Fourcc},
    reexports::wayland_server::protocol::wl_shm,
};

/// The shared-memory formats to announce, of those the renderer can read: eight bits per
/// channel only. Every client can draw to these (two of them are mandatory), and any one
/// of them is a good first choice.
pub fn shm_formats(supported: impl IntoIterator<Item = wl_shm::Format>) -> Vec<wl_shm::Format> {
    supported
        .into_iter()
        .filter(|format| {
            matches!(
                format,
                wl_shm::Format::Argb8888
                    | wl_shm::Format::Xrgb8888
                    | wl_shm::Format::Abgr8888
                    | wl_shm::Format::Xbgr8888
            )
        })
        .collect()
}

/// Whether a dmabuf format has eight bits per channel in one of the usual orders.
fn eight_bit(code: Fourcc) -> bool {
    matches!(
        code,
        Fourcc::Argb8888 | Fourcc::Xrgb8888 | Fourcc::Abgr8888 | Fourcc::Xbgr8888
    )
}

/// The renderer's dmabuf formats with the eight-bit ones first; the order is otherwise
/// the driver's. All formats stay on offer: a client that wants ten bits or floating
/// point asks for them by name.
pub fn dmabuf_formats(supported: impl IntoIterator<Item = Format>) -> Vec<Format> {
    let (first, rest): (Vec<Format>, Vec<Format>) =
        supported.into_iter().partition(|format| eight_bit(format.code));
    first.into_iter().chain(rest).collect()
}

#[cfg(test)]
mod tests {
    use smithay::backend::allocator::Modifier;

    use super::*;

    #[test]
    fn only_eight_bit_shared_memory_formats_are_announced() {
        let supported = [
            wl_shm::Format::Abgr2101010,
            wl_shm::Format::Argb8888,
            wl_shm::Format::Abgr16161616f,
            wl_shm::Format::Rgb565,
            wl_shm::Format::Xbgr8888,
            wl_shm::Format::Xrgb8888,
        ];
        assert_eq!(
            shm_formats(supported),
            [
                wl_shm::Format::Argb8888,
                wl_shm::Format::Xbgr8888,
                wl_shm::Format::Xrgb8888
            ]
        );
        assert!(shm_formats([wl_shm::Format::Argb2101010]).is_empty());
    }

    #[test]
    fn eight_bit_dmabuf_formats_come_first_and_none_is_dropped() {
        let format = |code, modifier| Format { code, modifier };
        let supported = [
            format(Fourcc::Abgr16161616f, Modifier::Linear),
            format(Fourcc::Argb2101010, Modifier::Linear),
            format(Fourcc::Argb8888, Modifier::Invalid),
            format(Fourcc::Argb8888, Modifier::Linear),
            format(Fourcc::Nv12, Modifier::Linear),
            format(Fourcc::Xbgr8888, Modifier::Linear),
        ];
        let ordered = dmabuf_formats(supported);
        let codes: Vec<Fourcc> = ordered.iter().map(|format| format.code).collect();
        assert_eq!(
            codes,
            [
                Fourcc::Argb8888,
                Fourcc::Argb8888,
                Fourcc::Xbgr8888,
                Fourcc::Abgr16161616f,
                Fourcc::Argb2101010,
                Fourcc::Nv12
            ]
        );
        // The modifiers of one format keep their order.
        assert_eq!(ordered[0].modifier, Modifier::Invalid);
        assert_eq!(ordered[1].modifier, Modifier::Linear);
        assert_eq!(ordered.len(), supported.len());
    }
}
