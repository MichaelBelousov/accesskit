// Copyright 2026 The AccessKit Authors. All rights reserved.
// Licensed under the Apache License, Version 2.0 (found in
// the LICENSE-APACHE file) or the MIT license (found in
// the LICENSE-MIT file), at your option.

use accesskit::Rect;

/// Identifies a DOM element owned by the adapter. Never zero.
pub(crate) type ElementId = u32;

/// The element that holds the root of the mirrored tree.
pub(crate) const CONTAINER: ElementId = 0;

/// The DOM operations the adapter needs. On the web these are provided
/// by `accesskit_web.js`.
pub(crate) trait Host {
    fn element_new(&mut self, element: ElementId, tag: &'static str);
    fn element_free(&mut self, element: ElementId);
    fn set_children(&mut self, element: ElementId, children: &[ElementId]);
    fn set_attribute(&mut self, element: ElementId, name: &'static str, value: &str);
    fn remove_attribute(&mut self, element: ElementId, name: &'static str);
    fn set_text(&mut self, element: ElementId, text: Option<&str>);
    fn set_value(&mut self, element: ElementId, value: &str);
    /// Bounds are in the coordinate space of the tree's container.
    fn set_bounds(&mut self, element: ElementId, bounds: Option<Rect>);
    fn set_focus(&mut self, element: Option<ElementId>);
    fn update_end(&mut self);
    /// What was entered in the form around `element` was accepted.
    fn submit(&mut self, element: ElementId);
}

#[cfg(target_arch = "wasm32")]
pub(crate) use web::WebHost;

#[cfg(target_arch = "wasm32")]
mod web {
    use accesskit::Rect;

    use super::{ElementId, Host};

    // The prefix keeps these apart from the C bindings' own functions,
    // which are linked into the same module.
    //
    // Names and tags are always `&'static str`, so the shim may cache
    // their decoded form by address.
    #[link(wasm_import_module = "accesskit_web")]
    unsafe extern "C" {
        fn accesskit_web_host_new(context: usize, host_id: *const u8, host_id_len: usize);
        fn accesskit_web_host_free(context: usize);
        fn accesskit_web_host_element_new(
            context: usize,
            element: ElementId,
            tag: *const u8,
            tag_len: usize,
        );
        fn accesskit_web_host_element_free(context: usize, element: ElementId);
        fn accesskit_web_host_set_children(
            context: usize,
            element: ElementId,
            children: *const ElementId,
            children_len: usize,
        );
        fn accesskit_web_host_set_attribute(
            context: usize,
            element: ElementId,
            name: *const u8,
            name_len: usize,
            value: *const u8,
            value_len: usize,
        );
        fn accesskit_web_host_remove_attribute(
            context: usize,
            element: ElementId,
            name: *const u8,
            name_len: usize,
        );
        fn accesskit_web_host_set_text(
            context: usize,
            element: ElementId,
            has_text: bool,
            text: *const u8,
            text_len: usize,
        );
        fn accesskit_web_host_set_value(
            context: usize,
            element: ElementId,
            value: *const u8,
            value_len: usize,
        );
        fn accesskit_web_host_set_bounds(
            context: usize,
            element: ElementId,
            has_bounds: bool,
            x0: f64,
            y0: f64,
            x1: f64,
            y1: f64,
        );
        fn accesskit_web_host_set_focus(context: usize, element: ElementId);
        fn accesskit_web_host_update_end(context: usize);
        fn accesskit_web_host_submit(context: usize, element: ElementId);
    }

    pub(crate) struct WebHost {
        context: usize,
    }

    impl WebHost {
        /// `context` is passed back to `accesskit_web_event`.
        pub(crate) fn new(context: usize, host_id: &str) -> Self {
            unsafe { accesskit_web_host_new(context, host_id.as_ptr(), host_id.len()) };
            Self { context }
        }
    }

    impl Drop for WebHost {
        fn drop(&mut self) {
            unsafe { accesskit_web_host_free(self.context) };
        }
    }

    impl Host for WebHost {
        fn element_new(&mut self, element: ElementId, tag: &'static str) {
            unsafe {
                accesskit_web_host_element_new(self.context, element, tag.as_ptr(), tag.len())
            };
        }

        fn element_free(&mut self, element: ElementId) {
            unsafe { accesskit_web_host_element_free(self.context, element) };
        }

        fn set_children(&mut self, element: ElementId, children: &[ElementId]) {
            unsafe {
                accesskit_web_host_set_children(
                    self.context,
                    element,
                    children.as_ptr(),
                    children.len(),
                )
            };
        }

        fn set_attribute(&mut self, element: ElementId, name: &'static str, value: &str) {
            unsafe {
                accesskit_web_host_set_attribute(
                    self.context,
                    element,
                    name.as_ptr(),
                    name.len(),
                    value.as_ptr(),
                    value.len(),
                )
            };
        }

        fn remove_attribute(&mut self, element: ElementId, name: &'static str) {
            unsafe {
                accesskit_web_host_remove_attribute(
                    self.context,
                    element,
                    name.as_ptr(),
                    name.len(),
                )
            };
        }

        fn set_text(&mut self, element: ElementId, text: Option<&str>) {
            let (ptr, len) = text.map_or((core::ptr::null(), 0), |t| (t.as_ptr(), t.len()));
            unsafe { accesskit_web_host_set_text(self.context, element, text.is_some(), ptr, len) };
        }

        fn set_value(&mut self, element: ElementId, value: &str) {
            unsafe {
                accesskit_web_host_set_value(self.context, element, value.as_ptr(), value.len())
            };
        }

        fn set_bounds(&mut self, element: ElementId, bounds: Option<Rect>) {
            let r = bounds.unwrap_or(Rect::ZERO);
            unsafe {
                accesskit_web_host_set_bounds(
                    self.context,
                    element,
                    bounds.is_some(),
                    r.x0,
                    r.y0,
                    r.x1,
                    r.y1,
                )
            };
        }

        fn set_focus(&mut self, element: Option<ElementId>) {
            unsafe { accesskit_web_host_set_focus(self.context, element.unwrap_or(0)) };
        }

        fn update_end(&mut self) {
            unsafe { accesskit_web_host_update_end(self.context) };
        }

        fn submit(&mut self, element: ElementId) {
            unsafe { accesskit_web_host_submit(self.context, element) };
        }
    }
}
