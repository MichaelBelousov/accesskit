// Copyright 2023 The AccessKit Authors. All rights reserved.
// Licensed under the Apache License, Version 2.0 (found in
// the LICENSE-APACHE file) or the MIT license (found in
// the LICENSE-MIT file), at your option.

use accesskit::{Action, ActionData, ActionRequest, NodeId, Rect, TreeId, TreeUpdate};
use accesskit_consumer::{FullNodeId, NodeRef, Tree, TreeChangeHandler, TreeState};
use hashbrown::HashMap;

use crate::{
    filters::filter,
    host::{CONTAINER, ElementId, Host},
    node::{ATTRIBUTES, AttributeValue, NodeWrapper},
};

const MAX_TREE_DEPTH: usize = 100_000;

/// What the mirror last told the host about an element.
struct Element {
    id: ElementId,
    tag: &'static str,
    generation: u32,
    attributes: Vec<(u8, AttributeValue)>,
    text: Option<String>,
    /// `None` if the element has no value property, or if the browser
    /// changed it and it has to be written again.
    value: Option<String>,
    bounds: Option<Rect>,
    children: Vec<ElementId>,
}

struct Properties {
    attributes: Vec<(u8, AttributeValue)>,
    text: Option<String>,
    value: Option<String>,
    bounds: Option<Rect>,
}

fn apply(host: &mut impl Host, element: &mut Element, new: Properties) {
    let id = element.id;
    let old = &element.attributes;
    let (mut i, mut j) = (0, 0);
    while i < old.len() || j < new.attributes.len() {
        let removed = old.get(i).map(|(index, _)| *index);
        let added = new.attributes.get(j).map(|(index, _)| *index);
        match (removed, added) {
            (Some(removed), Some(added)) if removed == added => {
                if old[i].1 != new.attributes[j].1 {
                    host.set_attribute(id, ATTRIBUTES[added as usize].0, &new.attributes[j].1);
                }
                i += 1;
                j += 1;
            }
            (Some(removed), Some(added)) if removed < added => {
                host.remove_attribute(id, ATTRIBUTES[removed as usize].0);
                i += 1;
            }
            (Some(removed), None) => {
                host.remove_attribute(id, ATTRIBUTES[removed as usize].0);
                i += 1;
            }
            (_, Some(added)) => {
                host.set_attribute(id, ATTRIBUTES[added as usize].0, &new.attributes[j].1);
                j += 1;
            }
            (None, None) => unreachable!(),
        }
    }
    element.attributes = new.attributes;

    if element.text != new.text {
        host.set_text(id, new.text.as_deref());
        element.text = new.text;
    }
    if let Some(value) = &new.value
        && element.value.as_ref() != Some(value)
    {
        host.set_value(id, value);
    }
    element.value = new.value;
    if element.bounds != new.bounds {
        host.set_bounds(id, new.bounds);
        element.bounds = new.bounds;
    }
}

/// Keeps the host's elements in step with the filtered tree.
struct Mirror<H: Host> {
    host: H,
    elements: HashMap<FullNodeId, Element>,
    nodes: HashMap<ElementId, FullNodeId>,
    last_element: ElementId,
    generation: u32,
    root: Option<ElementId>,
    focus: Option<ElementId>,
    password_values: HashMap<(TreeId, NodeId), String>,
    submitted: Option<(TreeId, NodeId)>,
    dirty: bool,
}

impl<H: Host> Mirror<H> {
    fn new(host: H) -> Self {
        Self {
            host,
            elements: HashMap::new(),
            nodes: HashMap::new(),
            last_element: CONTAINER,
            generation: 0,
            root: None,
            focus: None,
            password_values: HashMap::new(),
            submitted: None,
            dirty: false,
        }
    }

    fn properties(&self, node: &NodeRef) -> Properties {
        let wrapper = NodeWrapper(node);
        let value = if node.is_password_input() && wrapper.has_value_property() {
            let (node_id, tree_id) = node.locate();
            Some(
                self.password_values
                    .get(&(tree_id, node_id))
                    .cloned()
                    .unwrap_or_default(),
            )
        } else {
            wrapper.value()
        };
        Properties {
            attributes: wrapper.attributes(),
            text: wrapper.text_content(),
            value,
            bounds: wrapper.bounds(),
        }
    }

    fn sync_node(&mut self, node: &NodeRef) -> ElementId {
        let wrapper = NodeWrapper(node);
        let key = node.id();
        let tag = wrapper.tag();
        let properties = self.properties(node);

        if self
            .elements
            .get(&key)
            .is_some_and(|element| element.tag != tag)
        {
            let element = self.elements.remove(&key).unwrap();
            self.host.element_free(element.id);
            self.nodes.remove(&element.id);
        }

        if !self.elements.contains_key(&key) {
            self.last_element += 1;
            let id = self.last_element;
            self.host.element_new(id, tag);
            self.nodes.insert(id, key);
            self.elements.insert(
                key,
                Element {
                    id,
                    tag,
                    generation: 0,
                    attributes: Vec::new(),
                    text: None,
                    value: None,
                    bounds: None,
                    children: Vec::new(),
                },
            );
        }

        let element = self.elements.get_mut(&key).unwrap();
        element.generation = self.generation;
        let id = element.id;
        apply(&mut self.host, element, properties);

        let children: Vec<ElementId> = if wrapper.is_leaf() {
            Vec::new()
        } else {
            node.filtered_children(&filter)
                .map(|child| self.sync_node(&child))
                .collect()
        };
        let element = self.elements.get_mut(&key).unwrap();
        if element.children != children {
            self.host.set_children(id, &children);
            element.children = children;
        }
        id
    }

    fn element_for(&self, node: &NodeRef) -> Option<ElementId> {
        let mut current = Some(*node);
        for _ in 0..MAX_TREE_DEPTH {
            let node = current?;
            if let Some(element) = self.elements.get(&node.id()) {
                return Some(element.id);
            }
            current = node.parent();
        }
        None
    }

    fn sync(&mut self, state: &TreeState) {
        self.dirty = false;
        self.generation = self.generation.wrapping_add(1);

        let root = self.sync_node(&state.root());
        if self.root != Some(root) {
            self.host.set_children(CONTAINER, &[root]);
            self.root = Some(root);
        }

        // Elements are freed only after the survivors have been moved
        // to their new parents.
        let generation = self.generation;
        let host = &mut self.host;
        let nodes = &mut self.nodes;
        self.elements.retain(|_, element| {
            if element.generation == generation {
                return true;
            }
            host.element_free(element.id);
            nodes.remove(&element.id);
            false
        });
        self.password_values.retain(|(tree_id, node_id), _| {
            state.node_by_tree_local_id(*node_id, *tree_id).is_some()
        });

        let focus = state.focus().and_then(|node| self.element_for(&node));
        if self.focus != focus {
            self.host.set_focus(focus);
            self.focus = focus;
        }
        self.host.update_end();

        if let Some((tree_id, node_id)) = self.submitted.take()
            && let Some(node) = state.node_by_tree_local_id(node_id, tree_id)
            && let Some(element) = self.element_for(&node)
        {
            self.host.submit(element);
        }
    }
}

#[derive(Default)]
struct ChangeTracker {
    changed: bool,
}

impl TreeChangeHandler for ChangeTracker {
    fn node_added(&mut self, _node: &NodeRef) {
        self.changed = true;
    }

    fn node_updated(&mut self, _old_node: &NodeRef, _new_node: &NodeRef) {
        self.changed = true;
    }

    fn focus_moved(&mut self, _old_node: Option<&NodeRef>, _new_node: Option<&NodeRef>) {
        self.changed = true;
    }

    fn node_removed(&mut self, _node: &NodeRef) {
        self.changed = true;
    }
}

#[derive(Debug, PartialEq)]
pub(crate) enum Event {
    Click,
    Focus,
    /// The browser changed the value of a form control.
    Input(String),
}

pub(crate) struct Core<H: Host> {
    tree: Option<Tree>,
    is_host_focused: bool,
    mirror: Mirror<H>,
}

impl<H: Host> Core<H> {
    pub(crate) fn new(host: H, initial_state: Option<TreeUpdate>) -> Self {
        let mut core = Self {
            tree: None,
            is_host_focused: true,
            mirror: Mirror::new(host),
        };
        if let Some(initial_state) = initial_state {
            core.update_if_active(|| initial_state);
        }
        core
    }

    pub(crate) fn update_if_active(&mut self, update_factory: impl FnOnce() -> TreeUpdate) {
        match &mut self.tree {
            None => {
                let tree = Tree::new(update_factory(), self.is_host_focused);
                self.mirror.sync(tree.state());
                self.tree = Some(tree);
            }
            Some(tree) => {
                let mut tracker = ChangeTracker::default();
                tree.update_and_process_changes(update_factory(), &mut tracker);
                if tracker.changed || self.mirror.dirty {
                    self.mirror.sync(tree.state());
                }
            }
        }
    }

    pub(crate) fn update_host_focus_state(&mut self, is_focused: bool) {
        self.is_host_focused = is_focused;
        if let Some(tree) = &mut self.tree {
            let mut tracker = ChangeTracker::default();
            tree.update_host_focus_state_and_process_changes(is_focused, &mut tracker);
            if tracker.changed {
                self.mirror.sync(tree.state());
            }
        }
    }

    pub(crate) fn set_password_value(&mut self, tree_id: TreeId, node_id: NodeId, value: &str) {
        let key = (tree_id, node_id);
        if self
            .mirror
            .password_values
            .get(&key)
            .is_some_and(|old| old == value)
        {
            return;
        }
        self.mirror.password_values.insert(key, value.to_string());
        self.mirror.dirty = true;
    }

    pub(crate) fn form_submitted(&mut self, tree_id: TreeId, node_id: NodeId) {
        self.mirror.submitted = Some((tree_id, node_id));
        self.mirror.dirty = true;
    }

    pub(crate) fn handle_event(
        &mut self,
        element: ElementId,
        event: Event,
    ) -> Option<ActionRequest> {
        let state = self.tree.as_ref()?.state();
        let key = *self.mirror.nodes.get(&element)?;
        let node = state.node_by_id(key)?;
        let (node, action, data) = match event {
            Event::Click => {
                // The event may come from an element inside a clickable one.
                let mut clickable = Some(node);
                for _ in 0..MAX_TREE_DEPTH {
                    match clickable {
                        Some(candidate) if !candidate.is_clickable(&filter) => {
                            clickable = candidate.filtered_parent(&filter);
                        }
                        _ => break,
                    }
                }
                if let Some(clickable) = clickable {
                    (clickable, Action::Click, None)
                } else if node.is_focusable(&filter) && !node.is_focused() {
                    (node, Action::Focus, None)
                } else {
                    return None;
                }
            }
            Event::Focus => {
                if node.is_focused() || !node.supports_action(Action::Focus, &filter) {
                    return None;
                }
                (node, Action::Focus, None)
            }
            Event::Input(value) => {
                if let Some(element) = self.mirror.elements.get_mut(&key) {
                    element.value = None;
                }
                if !node.supports_action(Action::SetValue, &filter) {
                    return None;
                }
                (
                    node,
                    Action::SetValue,
                    Some(ActionData::Value(value.into())),
                )
            }
        };
        let (target_node, target_tree) = node.locate();
        Some(ActionRequest {
            action,
            target_tree,
            target_node,
            data,
        })
    }
}

#[cfg(target_arch = "wasm32")]
pub use web::{Adapter, accesskit_web_alloc, accesskit_web_event};

#[cfg(target_arch = "wasm32")]
mod web {
    use accesskit::{ActionHandler, ActivationHandler, NodeId, TreeId, TreeUpdate};
    use std::cell::RefCell;

    use super::{Core, Event};
    use crate::host::{ElementId, WebHost};

    const EVENT_CLICK: u32 = 1;
    const EVENT_FOCUS: u32 = 2;
    const EVENT_INPUT: u32 = 3;

    pub struct Context {
        core: RefCell<Option<Core<WebHost>>>,
        action_handler: RefCell<Box<dyn ActionHandler>>,
    }

    /// Mirrors an accessibility tree into DOM elements laid over a host
    /// element, by way of the functions in `accesskit_web.js`.
    pub struct Adapter {
        context: Box<Context>,
    }

    impl Adapter {
        /// Create an adapter for the host element registered with the shim
        /// as `host_id`, or failing that the element with that ID.
        ///
        /// There is no way to detect assistive technologies on the web,
        /// so the adapter is always active: the activation handler is called
        /// before this function returns.
        ///
        /// The action handler is called on the main thread, from DOM event
        /// handlers.
        pub fn new(
            host_id: &str,
            mut activation_handler: impl ActivationHandler,
            action_handler: impl 'static + ActionHandler,
        ) -> Self {
            let context = Box::new(Context {
                core: RefCell::new(None),
                action_handler: RefCell::new(Box::new(action_handler)),
            });
            let host = WebHost::new(&*context as *const Context as usize, host_id);
            let core = Core::new(host, activation_handler.request_initial_tree());
            *context.core.borrow_mut() = Some(core);
            Self { context }
        }

        fn with_core(&mut self, f: impl FnOnce(&mut Core<WebHost>)) {
            if let Some(core) = self.context.core.borrow_mut().as_mut() {
                f(core);
            }
        }

        /// Apply a tree update to the DOM. Since the adapter is always
        /// active, `update_factory` is always called.
        pub fn update_if_active(&mut self, update_factory: impl FnOnce() -> TreeUpdate) {
            self.with_core(|core| core.update_if_active(update_factory));
        }

        /// Update the tree state based on whether the host element,
        /// or anything standing in for it, has keyboard focus.
        pub fn update_host_focus_state(&mut self, is_focused: bool) {
            self.with_core(|core| core.update_host_focus_state(is_focused));
        }

        /// Provide the actual text of a [`Role::PasswordInput`] node,
        /// which the tree itself must never contain. Without it
        /// the node's `<input type="password">` is left empty, and
        /// a password manager has nothing to save.
        ///
        /// The value takes effect on the next tree update, and is forgotten
        /// when the node is removed.
        ///
        /// [`Role::PasswordInput`]: accesskit::Role::PasswordInput
        pub fn set_password_value(&mut self, tree_id: TreeId, node_id: NodeId, value: &str) {
            self.with_core(|core| core.set_password_value(tree_id, node_id, value));
        }

        /// Tell the browser that what was entered in a form was accepted,
        /// for instance that logging in worked. This is when a password
        /// manager offers to save a new password. `node_id` can be the form,
        /// or anything in it, such as the password input.
        ///
        /// The browser is told once the next tree update is applied,
        /// so the form's elements have their final values by then.
        pub fn form_submitted(&mut self, tree_id: TreeId, node_id: NodeId) {
            self.with_core(|core| core.form_submitted(tree_id, node_id));
        }
    }

    /// Allocate a buffer for the data of [`accesskit_web_event`].
    #[unsafe(no_mangle)]
    pub extern "C" fn accesskit_web_alloc(len: usize) -> *mut u8 {
        Box::into_raw(vec![0u8; len].into_boxed_slice()) as *mut u8
    }

    /// Called by the shim for DOM events on the adapter's elements.
    /// Returns whether the event led to an action request.
    ///
    /// # Safety
    ///
    /// `context` must come from `accesskit_web_host_new`, with no
    /// `accesskit_web_host_free` since. `data` must be null or come
    /// from [`accesskit_web_alloc`] with the same `len`; this function
    /// takes ownership of it.
    #[unsafe(no_mangle)]
    pub unsafe extern "C" fn accesskit_web_event(
        context: *const Context,
        element: ElementId,
        kind: u32,
        data: *mut u8,
        len: usize,
    ) -> bool {
        let data = if data.is_null() {
            Box::default()
        } else {
            unsafe { Box::from_raw(core::ptr::slice_from_raw_parts_mut(data, len)) }
        };
        let event = match kind {
            EVENT_CLICK => Event::Click,
            EVENT_FOCUS => Event::Focus,
            EVENT_INPUT => Event::Input(String::from_utf8_lossy(&data).into_owned()),
            _ => return false,
        };
        let context = unsafe { &*context };
        // The adapter is busy when the event is a side effect
        // of its own DOM changes, which isn't something to report.
        let request = match context.core.try_borrow_mut() {
            Ok(mut core) => core
                .as_mut()
                .and_then(|core| core.handle_event(element, event)),
            Err(_) => None,
        };
        if let Some(request) = request
            && let Ok(mut action_handler) = context.action_handler.try_borrow_mut()
        {
            action_handler.do_action(request);
            return true;
        }
        false
    }
}
