//! An element as tall as a share of what is in it, the rest cut off (DESIGN §13 P5-237): what is
//! opened in a chat comes out from under its line, and goes back.
use gpui::{
    AnyElement, App, AvailableSpace, Bounds, ContentMask, Element, ElementId, GlobalElementId,
    InspectorElementId, IntoElement, LayoutId, Pixels, Style, Window, size,
};

pub struct Unfold {
    inside: AnyElement,
    width: Pixels,
    share: f32,
}

/// `inside`, `width` wide, with only `share` of its height, 0 to 1, from its top.
pub fn unfold(inside: impl IntoElement, width: Pixels, share: f32) -> Unfold {
    Unfold {
        inside: inside.into_any_element(),
        width,
        share,
    }
}

impl IntoElement for Unfold {
    type Element = Self;

    fn into_element(self) -> Self {
        self
    }
}

impl Element for Unfold {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        // Measured here, by a width that is known: nothing else can be laid out once GPUI asks an
        // element for its size.
        let room = size(self.width.into(), AvailableSpace::MinContent);
        let whole = self.inside.layout_as_root(room, window, cx);
        let style = Style {
            size: size(self.width.into(), (whole.height * self.share).into()),
            ..Style::default()
        };
        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        window.with_content_mask(Some(ContentMask { bounds }), |window| {
            self.inside.prepaint_at(bounds.origin, window, cx)
        });
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        window.with_content_mask(Some(ContentMask { bounds }), |window| {
            self.inside.paint(window, cx)
        });
    }
}
