// Copyright 2026 The AccessKit Authors. All rights reserved.
// Licensed under the Apache License, Version 2.0 (found in
// the LICENSE-APACHE file) or the MIT license (found in
// the LICENSE-MIT file), at your option.

use accesskit::{
    Action, ActionData, ActionRequest, Node, NodeId, Rect, Role, TreeId, TreeInfo, TreeUpdate,
};
use std::{
    cell::RefCell,
    collections::{BTreeMap, HashMap},
    fmt::Write,
    rc::Rc,
};

use crate::{
    adapter::{Core, Event},
    host::{CONTAINER, ElementId, Host},
};

#[derive(Default)]
struct FakeElement {
    tag: &'static str,
    attributes: BTreeMap<&'static str, String>,
    text: Option<String>,
    value: Option<String>,
    bounds: Option<Rect>,
    children: Vec<ElementId>,
}

#[derive(Default)]
struct FakeDom {
    elements: HashMap<ElementId, FakeElement>,
    root: Vec<ElementId>,
    focus: Option<ElementId>,
    /// Counts everything except `update_end`.
    operations: usize,
    value_writes: usize,
    updates: usize,
    /// Each submitted element, with the value the password input had then.
    submitted: Vec<(ElementId, Option<String>)>,
}

impl FakeDom {
    fn write_element(&self, id: ElementId, out: &mut String) {
        let element = &self.elements[&id];
        write!(out, "<{}", element.tag).unwrap();
        for (name, value) in &element.attributes {
            write!(out, " {name}=\"{value}\"").unwrap();
        }
        if let Some(value) = &element.value {
            write!(out, " value=\"{value}\"").unwrap();
        }
        out.push('>');
        if let Some(text) = &element.text {
            out.push_str(text);
        }
        for child in &element.children {
            self.write_element(*child, out);
        }
        write!(out, "</{}>", element.tag).unwrap();
    }

    fn html(&self) -> String {
        let mut out = String::new();
        for id in &self.root {
            self.write_element(*id, &mut out);
        }
        out
    }

    fn find(&self, attribute: &str, value: &str) -> ElementId {
        let mut found = self
            .elements
            .iter()
            .filter(|(_, element)| {
                element.attributes.get(attribute).map(String::as_str) == Some(value)
            })
            .map(|(id, _)| *id);
        let id = found.next().expect("no element matches");
        assert!(found.next().is_none(), "several elements match");
        id
    }
}

#[derive(Clone, Default)]
struct FakeHost(Rc<RefCell<FakeDom>>);

impl Host for FakeHost {
    fn element_new(&mut self, element: ElementId, tag: &'static str) {
        let mut dom = self.0.borrow_mut();
        dom.operations += 1;
        assert_ne!(element, CONTAINER);
        let previous = dom.elements.insert(
            element,
            FakeElement {
                tag,
                ..Default::default()
            },
        );
        assert!(previous.is_none());
    }

    fn element_free(&mut self, element: ElementId) {
        let mut dom = self.0.borrow_mut();
        dom.operations += 1;
        assert!(dom.elements.remove(&element).is_some());
        if dom.focus == Some(element) {
            dom.focus = None;
        }
        dom.root.retain(|id| *id != element);
        for other in dom.elements.values_mut() {
            other.children.retain(|id| *id != element);
        }
    }

    fn set_children(&mut self, element: ElementId, children: &[ElementId]) {
        let mut dom = self.0.borrow_mut();
        dom.operations += 1;
        for child in children {
            assert!(dom.elements.contains_key(child));
            dom.root.retain(|id| id != child);
            for other in dom.elements.values_mut() {
                other.children.retain(|id| id != child);
            }
        }
        if element == CONTAINER {
            dom.root = children.to_vec();
        } else {
            dom.elements.get_mut(&element).unwrap().children = children.to_vec();
        }
    }

    fn set_attribute(&mut self, element: ElementId, name: &'static str, value: &str) {
        let mut dom = self.0.borrow_mut();
        dom.operations += 1;
        let element = dom.elements.get_mut(&element).unwrap();
        element.attributes.insert(name, value.to_string());
    }

    fn remove_attribute(&mut self, element: ElementId, name: &'static str) {
        let mut dom = self.0.borrow_mut();
        dom.operations += 1;
        let element = dom.elements.get_mut(&element).unwrap();
        assert!(element.attributes.remove(name).is_some());
    }

    fn set_text(&mut self, element: ElementId, text: Option<&str>) {
        let mut dom = self.0.borrow_mut();
        dom.operations += 1;
        dom.elements.get_mut(&element).unwrap().text = text.map(str::to_string);
    }

    fn set_value(&mut self, element: ElementId, value: &str) {
        let mut dom = self.0.borrow_mut();
        dom.operations += 1;
        dom.value_writes += 1;
        dom.elements.get_mut(&element).unwrap().value = Some(value.to_string());
    }

    fn set_bounds(&mut self, element: ElementId, bounds: Option<Rect>) {
        let mut dom = self.0.borrow_mut();
        dom.operations += 1;
        dom.elements.get_mut(&element).unwrap().bounds = bounds;
    }

    fn set_focus(&mut self, element: Option<ElementId>) {
        let mut dom = self.0.borrow_mut();
        dom.operations += 1;
        if let Some(element) = element {
            assert!(dom.elements.contains_key(&element));
        }
        dom.focus = element;
    }

    fn update_end(&mut self) {
        self.0.borrow_mut().updates += 1;
    }

    fn submit(&mut self, element: ElementId) {
        let mut dom = self.0.borrow_mut();
        let password = dom.find("type", "password");
        let value = dom.elements[&password].value.clone();
        dom.submitted.push((element, value));
    }
}

const WINDOW: NodeId = NodeId(0);
const LABEL: NodeId = NodeId(1);
const PASSWORD: NodeId = NodeId(2);
const BUTTON: NodeId = NodeId(3);
const BUTTON_LABEL: NodeId = NodeId(4);
const GROUP_A: NodeId = NodeId(5);
const GROUP_B: NodeId = NodeId(6);
const ITEM: NodeId = NodeId(7);

fn window(children: &[NodeId]) -> Node {
    let mut node = Node::new(Role::Window);
    node.set_children(children.to_vec());
    node
}

fn label(text: &str) -> Node {
    let mut node = Node::new(Role::Label);
    node.set_value(text);
    node
}

fn password_input() -> Node {
    let mut node = Node::new(Role::PasswordInput);
    node.push_labelled_by(LABEL);
    node.add_action(Action::Focus);
    node.add_action(Action::SetValue);
    node.set_bounds(Rect::new(10.0, 20.0, 210.0, 50.0));
    node
}

fn button() -> Node {
    let mut node = Node::new(Role::Button);
    node.set_children(vec![BUTTON_LABEL]);
    node.add_action(Action::Click);
    node.add_action(Action::Focus);
    node
}

fn group(children: &[NodeId]) -> Node {
    let mut node = Node::new(Role::Group);
    node.set_children(children.to_vec());
    node
}

fn update(nodes: Vec<(NodeId, Node)>, focus: NodeId) -> TreeUpdate {
    TreeUpdate {
        nodes,
        tree: None,
        tree_id: TreeId::ROOT,
        focus,
    }
}

fn login_form(focus: NodeId) -> TreeUpdate {
    TreeUpdate {
        tree: Some(TreeInfo::new(WINDOW)),
        ..update(
            vec![
                (WINDOW, window(&[LABEL, PASSWORD, BUTTON])),
                (LABEL, label("Password")),
                (PASSWORD, password_input()),
                (BUTTON, button()),
                (BUTTON_LABEL, label("Save")),
            ],
            focus,
        )
    }
}

fn login_form_core() -> (Core<FakeHost>, Rc<RefCell<FakeDom>>) {
    let host = FakeHost::default();
    let dom = Rc::clone(&host.0);
    (Core::new(host, Some(login_form(PASSWORD))), dom)
}

const LOGIN_FORM_HTML: &str = concat!(
    "<div>",
    "<div>Password</div>",
    "<input aria-label=\"Password\" autocomplete=\"current-password\" tabindex=\"-1\"",
    " type=\"password\" value=\"\"></input>",
    "<div aria-label=\"Save\" role=\"button\" tabindex=\"-1\"><div>Save</div></div>",
    "</div>",
);

#[test]
fn initial_tree() {
    let (_core, dom) = login_form_core();
    let dom = dom.borrow();
    assert_eq!(dom.html(), LOGIN_FORM_HTML);
    let input = dom.find("type", "password");
    assert_eq!(dom.focus, Some(input));
    assert_eq!(
        dom.elements[&input].bounds,
        Some(Rect::new(10.0, 20.0, 210.0, 50.0))
    );
    assert_eq!(dom.updates, 1);
}

#[test]
fn deferred_initial_tree() {
    let host = FakeHost::default();
    let dom = Rc::clone(&host.0);
    let mut core = Core::new(host, None);
    assert_eq!(dom.borrow().html(), "");
    core.update_if_active(|| login_form(PASSWORD));
    assert_eq!(dom.borrow().html(), LOGIN_FORM_HTML);
}

#[test]
fn unchanged_update_does_nothing() {
    let (mut core, dom) = login_form_core();
    let before = dom.borrow().operations;
    core.update_if_active(|| login_form(PASSWORD));
    let dom = dom.borrow();
    assert_eq!(dom.operations, before);
    assert_eq!(dom.updates, 1);
}

#[test]
fn text_and_derived_labels_follow_the_tree() {
    let (mut core, dom) = login_form_core();
    core.update_if_active(|| {
        update(
            vec![
                (LABEL, label("Passphrase")),
                (BUTTON_LABEL, label("Log in")),
            ],
            PASSWORD,
        )
    });
    assert_eq!(
        dom.borrow().html(),
        LOGIN_FORM_HTML
            .replace("Password", "Passphrase")
            .replace("Save", "Log in")
    );
}

#[test]
fn password_value_comes_only_from_the_adapter() {
    let (mut core, dom) = login_form_core();
    let input = dom.borrow().find("type", "password");

    // Whatever the tree says about a password must not reach the element.
    core.update_if_active(|| {
        let mut node = password_input();
        node.set_value("\u{2022}\u{2022}\u{2022}");
        update(vec![(PASSWORD, node)], PASSWORD)
    });
    assert_eq!(dom.borrow().elements[&input].value.as_deref(), Some(""));

    core.set_password_value(TreeId::ROOT, PASSWORD, "hunter2");
    assert_eq!(dom.borrow().elements[&input].value.as_deref(), Some(""));
    core.update_if_active(|| update(Vec::new(), PASSWORD));
    assert_eq!(
        dom.borrow().elements[&input].value.as_deref(),
        Some("hunter2")
    );

    let before = dom.borrow().operations;
    core.set_password_value(TreeId::ROOT, PASSWORD, "hunter2");
    core.update_if_active(|| update(Vec::new(), PASSWORD));
    assert_eq!(dom.borrow().operations, before);
}

#[test]
fn a_submitted_form_is_reported_once_its_values_are_current() {
    let (mut core, dom) = login_form_core();
    let input = dom.borrow().find("type", "password");

    core.set_password_value(TreeId::ROOT, PASSWORD, "hunter2");
    core.form_submitted(TreeId::ROOT, PASSWORD);
    assert!(dom.borrow().submitted.is_empty());
    core.update_if_active(|| update(Vec::new(), PASSWORD));
    assert_eq!(
        dom.borrow().submitted,
        [(input, Some("hunter2".to_string()))]
    );

    core.update_if_active(|| update(Vec::new(), PASSWORD));
    assert_eq!(dom.borrow().submitted.len(), 1);

    // A node without an element stands for the nearest ancestor that has one.
    let button = dom.borrow().find("role", "button");
    core.form_submitted(TreeId::ROOT, BUTTON_LABEL);
    core.update_if_active(|| {
        let mut node = label("Save");
        node.set_hidden();
        update(vec![(BUTTON_LABEL, node)], PASSWORD)
    });
    assert_eq!(dom.borrow().submitted.len(), 2);
    assert_eq!(dom.borrow().submitted[1].0, button);

    core.form_submitted(TreeId::ROOT, NodeId(1000));
    core.update_if_active(|| update(Vec::new(), PASSWORD));
    assert_eq!(dom.borrow().submitted.len(), 2);
}

#[test]
fn revealing_a_password_keeps_the_element() {
    let (mut core, dom) = login_form_core();
    let input = dom.borrow().find("type", "password");
    core.set_password_value(TreeId::ROOT, PASSWORD, "hunter2");
    core.update_if_active(|| {
        let mut node = password_input();
        node.set_role(Role::TextInput);
        node.set_value("hunter2");
        update(vec![(PASSWORD, node)], PASSWORD)
    });
    let dom = dom.borrow();
    assert_eq!(dom.find("type", "text"), input);
    let element = &dom.elements[&input];
    assert_eq!(element.value.as_deref(), Some("hunter2"));
    assert!(!element.attributes.contains_key("autocomplete"));
    assert_eq!(dom.focus, Some(input));
}

#[test]
fn password_value_is_forgotten_with_the_node() {
    let (mut core, dom) = login_form_core();
    core.set_password_value(TreeId::ROOT, PASSWORD, "hunter2");
    core.update_if_active(|| update(vec![(WINDOW, window(&[LABEL, BUTTON]))], BUTTON));
    assert!(!dom.borrow().html().contains("input"));

    core.update_if_active(|| {
        update(
            vec![
                (WINDOW, window(&[LABEL, PASSWORD, BUTTON])),
                (PASSWORD, password_input()),
            ],
            PASSWORD,
        )
    });
    let dom = dom.borrow();
    let input = dom.find("type", "password");
    assert_eq!(dom.elements[&input].value.as_deref(), Some(""));
}

#[test]
fn children_are_reordered_and_removed() {
    let (mut core, dom) = login_form_core();
    let button = dom.borrow().find("role", "button");
    core.update_if_active(|| update(vec![(WINDOW, window(&[BUTTON, LABEL]))], BUTTON));
    let dom = dom.borrow();
    assert_eq!(
        dom.html(),
        concat!(
            "<div>",
            "<div aria-label=\"Save\" role=\"button\" tabindex=\"-1\"><div>Save</div></div>",
            "<div>Password</div>",
            "</div>",
        )
    );
    assert_eq!(dom.find("role", "button"), button);
    assert_eq!(dom.focus, Some(button));
    assert_eq!(dom.elements.len(), 4);
}

#[test]
fn moved_node_keeps_its_element() {
    let host = FakeHost::default();
    let dom = Rc::clone(&host.0);
    let mut item = Node::new(Role::CheckBox);
    item.set_label("Remember me");
    item.add_action(Action::Focus);
    let mut core = Core::new(
        host,
        Some(TreeUpdate {
            tree: Some(TreeInfo::new(WINDOW)),
            ..update(
                vec![
                    (WINDOW, window(&[GROUP_A, GROUP_B])),
                    (GROUP_A, group(&[ITEM])),
                    (GROUP_B, group(&[])),
                    (ITEM, item),
                ],
                ITEM,
            )
        }),
    );
    let checkbox = dom.borrow().find("role", "checkbox");

    core.update_if_active(|| update(vec![(GROUP_A, group(&[])), (GROUP_B, group(&[ITEM]))], ITEM));
    let dom = dom.borrow();
    assert_eq!(
        dom.html(),
        concat!(
            "<div>",
            "<div role=\"group\"></div>",
            "<div role=\"group\">",
            "<div aria-label=\"Remember me\" role=\"checkbox\" tabindex=\"-1\"></div>",
            "</div>",
            "</div>",
        )
    );
    assert_eq!(dom.find("role", "checkbox"), checkbox);
    assert_eq!(dom.focus, Some(checkbox));
}

#[test]
fn excluded_nodes_have_no_element() {
    let host = FakeHost::default();
    let dom = Rc::clone(&host.0);
    let mut hidden = label("secret");
    hidden.set_hidden();
    let mut container = Node::new(Role::GenericContainer);
    container.set_children(vec![BUTTON_LABEL]);
    let _core = Core::new(
        host,
        Some(TreeUpdate {
            tree: Some(TreeInfo::new(WINDOW)),
            ..update(
                vec![
                    (WINDOW, window(&[LABEL, GROUP_A])),
                    (LABEL, hidden),
                    (GROUP_A, container),
                    (BUTTON_LABEL, label("visible")),
                ],
                WINDOW,
            )
        }),
    );
    assert_eq!(
        dom.borrow().html(),
        "<div tabindex=\"-1\"><div>visible</div></div>"
    );
}

#[test]
fn focus_follows_the_tree_and_the_host() {
    let (mut core, dom) = login_form_core();
    let input = dom.borrow().find("type", "password");
    let button = dom.borrow().find("role", "button");

    core.update_if_active(|| update(Vec::new(), BUTTON));
    assert_eq!(dom.borrow().focus, Some(button));

    core.update_host_focus_state(false);
    assert_eq!(dom.borrow().focus, None);

    core.update_if_active(|| update(Vec::new(), PASSWORD));
    assert_eq!(dom.borrow().focus, None);

    core.update_host_focus_state(true);
    assert_eq!(dom.borrow().focus, Some(input));
}

fn request(action: Action, target_node: NodeId, data: Option<ActionData>) -> Option<ActionRequest> {
    Some(ActionRequest {
        action,
        target_tree: TreeId::ROOT,
        target_node,
        data,
    })
}

#[test]
fn events_become_action_requests() {
    let (mut core, dom) = login_form_core();
    let input = dom.borrow().find("type", "password");
    let button = dom.borrow().find("role", "button");
    let label = dom.borrow().root[0];

    assert_eq!(
        core.handle_event(button, Event::Click),
        request(Action::Click, BUTTON, None)
    );
    assert_eq!(
        core.handle_event(button, Event::Focus),
        request(Action::Focus, BUTTON, None)
    );
    // The input has focus already and can't be clicked.
    assert_eq!(core.handle_event(input, Event::Click), None);
    assert_eq!(core.handle_event(input, Event::Focus), None);
    assert_eq!(
        core.handle_event(input, Event::Input("filled".into())),
        request(
            Action::SetValue,
            PASSWORD,
            Some(ActionData::Value("filled".into()))
        )
    );
    assert_eq!(core.handle_event(label, Event::Click), None);
    assert_eq!(core.handle_event(1000, Event::Click), None);

    // A click inside a clickable element is a click on that element.
    let button_label = dom.borrow().elements[&button].children[0];
    assert_eq!(
        core.handle_event(button_label, Event::Click),
        request(Action::Click, BUTTON, None)
    );
}

#[test]
fn value_is_written_again_after_the_browser_changes_it() {
    let (mut core, dom) = login_form_core();
    let input = dom.borrow().find("type", "password");
    let before = dom.borrow().value_writes;

    core.update_if_active(|| update(vec![(LABEL, label("Passphrase"))], PASSWORD));
    assert_eq!(dom.borrow().value_writes, before);

    core.handle_event(input, Event::Input("filled".into()));
    core.update_if_active(|| update(vec![(LABEL, label("Password"))], PASSWORD));
    assert_eq!(dom.borrow().value_writes, before + 1);
    assert_eq!(dom.borrow().elements[&input].value.as_deref(), Some(""));
}
