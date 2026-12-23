// Copyright 2026 The AccessKit Authors. All rights reserved.
// Licensed under the Apache License, Version 2.0 (found in
// the LICENSE-APACHE file) or the MIT license (found in
// the LICENSE-MIT file), at your option.

// The DOM side of the AccessKit web adapter. The adapter itself is compiled
// to WebAssembly and has no access to the DOM, so it calls the functions in
// `AccessKitWeb.imports`, and is told about DOM events through the
// `accesskit_web_event` function it exports.

const EVENT_CLICK = 1;
const EVENT_FOCUS = 2;
const EVENT_INPUT = 3;

const STYLE_ID = "accesskit-web-style";

// The elements have to be rendered for the browser to treat them as real
// (password managers in particular skip elements with no opacity), so each
// visible part is made transparent instead. Every element is positioned
// against the root, whatever its parent, so that bounds can be used as is.
const STYLE = `
.accesskit-root {
    position: absolute; left: 0; top: 0; overflow: hidden;
    margin: 0; padding: 0; border: 0;
    transform: translate(0);
    pointer-events: none; user-select: none; -webkit-user-select: none;
    forced-color-adjust: none;
}
.accesskit-root * {
    position: fixed; left: 0; top: 0; width: 0; height: 0; overflow: hidden;
    box-sizing: border-box; margin: 0; padding: 0; border: 0; outline: none;
    background: transparent; color: transparent; white-space: pre;
    pointer-events: none; cursor: inherit;
}
.accesskit-root input, .accesskit-root textarea {
    appearance: none; resize: none; font-size: 16px;
    caret-color: transparent; -webkit-text-fill-color: transparent;
    pointer-events: var(--accesskit-input-pointer-events, none);
}
.accesskit-root ::selection { background: transparent; color: transparent; }
.accesskit-root ::placeholder { color: transparent; }
.accesskit-root ::-ms-reveal { display: none; }
.accesskit-root :autofill {
    -webkit-text-fill-color: transparent; filter: none;
    transition: background-color 1000000s;
}
`;

const utf8Decoder = new TextDecoder();
const utf8Encoder = new TextEncoder();

/**
 * @typedef {object} ElementRecord
 * @property {HTMLElement} element
 * @property {Text | null} text
 * @property {string | undefined} value what the application says the value is
 * @property {[number, number, number, number] | null} bounds
 */

/**
 * @typedef {object} AdapterState
 * @property {number} context
 * @property {Element} host
 * @property {HTMLFormElement} root
 * @property {Map<number, ElementRecord>} records
 * @property {WeakMap<Element, number>} ids
 * @property {HTMLElement | null} focus the element for the tree's focus
 * @property {number} left
 * @property {number} top
 * @property {number} scaleX
 * @property {number} scaleY
 * @property {boolean} updating
 * @property {Element | null} focusBefore what had focus when an update
 *   began, if it was the host or one of the adapter's elements
 * @property {boolean} focusMoved whether the tree's focus changed in an update
 */

export class AccessKitWeb {
    /** @type {WebAssembly.Memory | undefined} */
    memory;
    /** @type {WebAssembly.Exports | undefined} */
    exports;
    /** @type {Map<string, Element>} */
    hosts = new Map();
    /** @type {WeakMap<Element, HTMLFormElement>} */
    roots = new WeakMap();
    /** @type {Map<number, AdapterState>} */
    adapters = new Map();
    /** Decoded tag and attribute names, which have static addresses.
     * @type {Map<number, string>} */
    names = new Map();

    /**
     * @param {object} [options]
     * @param {boolean} [options.inputPointerEvents] Let form controls
     *   receive pointer events, which password managers and virtual
     *   keyboards expect. The page then has to pass the events it wants
     *   on to the application, by listening on `rootFor(host)`.
     */
    constructor(options = {}) {
        this.inputPointerEvents = options.inputPointerEvents ?? false;
        /** Goes in the import object as the `accesskit_web` module. */
        this.imports = {
            accesskit_web_host_new: this.adapterNew.bind(this),
            accesskit_web_host_free: this.adapterFree.bind(this),
            accesskit_web_host_element_new: this.elementNew.bind(this),
            accesskit_web_host_element_free: this.elementFree.bind(this),
            accesskit_web_host_set_children: this.setChildren.bind(this),
            accesskit_web_host_set_attribute: this.setAttribute.bind(this),
            accesskit_web_host_remove_attribute: this.removeAttribute.bind(this),
            accesskit_web_host_set_text: this.setText.bind(this),
            accesskit_web_host_set_value: this.setValue.bind(this),
            accesskit_web_host_set_bounds: this.setBounds.bind(this),
            accesskit_web_host_set_focus: this.setFocus.bind(this),
            accesskit_web_host_update_end: this.updateEnd.bind(this),
            accesskit_web_host_submit: this.submit.bind(this),
        };
    }

    /**
     * Call once the module is instantiated, before it creates an adapter.
     * The instance has to export `memory`, `accesskit_web_alloc` and
     * `accesskit_web_event`.
     * @param {WebAssembly.Instance} instance
     */
    attach(instance) {
        this.exports = instance.exports;
        this.memory = /** @type {WebAssembly.Memory} */ (instance.exports.memory);
    }

    /**
     * Name an element so that an adapter can be created for it. An adapter
     * can also name any element by its ID.
     * @param {string} id
     * @param {Element} element
     */
    setHost(id, element) {
        this.hosts.set(id, element);
    }

    /**
     * The element that contains everything adapters create for `host`. It is
     * in the document, right after the host, while the host has an adapter.
     * DOM events on an adapter's elements bubble up to it.
     *
     * It is a form, so that every form control has one. A password manager
     * only saves what was entered in a form.
     * @param {Element} host
     * @returns {HTMLFormElement}
     */
    rootFor(host) {
        let root = this.roots.get(host);
        if (root) return root;

        const doc = host.ownerDocument;
        if (!doc.getElementById(STYLE_ID)) {
            const style = doc.createElement("style");
            style.id = STYLE_ID;
            style.textContent = STYLE;
            doc.head.append(style);
        }
        root = doc.createElement("form");
        root.className = "accesskit-root";
        root.noValidate = true;
        root.setAttribute("role", "application");
        if (this.inputPointerEvents) {
            root.style.setProperty("--accesskit-input-pointer-events", "auto");
        }
        root.addEventListener("click", (ev) => this.onEvent(host, ev, EVENT_CLICK));
        root.addEventListener("focusin", (ev) => this.onEvent(host, ev, EVENT_FOCUS));
        root.addEventListener("input", (ev) => this.onInput(host, ev));
        root.addEventListener("submit", (ev) => ev.preventDefault());
        this.roots.set(host, root);
        return root;
    }

    /**
     * The element for the node that has focus in the tree, whether or not
     * it has focus in the document.
     * @param {Element} host
     * @returns {HTMLElement | null}
     */
    focusTarget(host) {
        return this.stateFor(host)?.focus ?? null;
    }

    /**
     * Whether one of the elements created for `host` has the document's focus.
     * @param {Element} host
     * @returns {boolean}
     */
    containsFocus(host) {
        return this.roots.get(host)?.contains(host.ownerDocument.activeElement) ?? false;
    }

    /**
     * Give the document's focus to the element that has focus in the tree.
     * The adapter does this itself when the tree's focus moves, as long as
     * the document's focus is on the host or one of the adapter's elements.
     * @param {Element} host
     * @returns {boolean} whether there is such an element
     */
    focus(host) {
        const state = this.stateFor(host);
        if (!state?.focus) return false;
        this.focusElement(state, state.focus);
        return true;
    }

    /**
     * The application's value for one of the adapter's form controls,
     * which is not the control's own value while the browser is editing it.
     * @param {Element} element
     * @returns {string | undefined}
     */
    valueOf(element) {
        for (const state of this.adapters.values()) {
            const id = state.ids.get(element);
            if (id !== undefined) return state.records.get(id)?.value;
        }
        return undefined;
    }

    /** @returns {AdapterState | undefined} */
    stateFor(host) {
        for (const state of this.adapters.values()) {
            if (state.host === host) return state;
        }
        return undefined;
    }

    bytes(ptr, len) {
        return new Uint8Array(this.memory.buffer, ptr, len);
    }

    string(ptr, len) {
        return utf8Decoder.decode(this.bytes(ptr, len));
    }

    name(ptr, len) {
        const key = ptr * 0x10000 + len;
        let name = this.names.get(key);
        if (name === undefined) {
            name = this.string(ptr, len);
            this.names.set(key, name);
        }
        return name;
    }

    /** @returns {AdapterState} */
    begin(context) {
        const state = this.adapters.get(context);
        if (!state.updating) {
            state.updating = true;
            const active = state.host.ownerDocument.activeElement;
            state.focusBefore = this.owns(state, active) ? active : null;
            state.focusMoved = false;
        }
        return state;
    }

    /**
     * @param {AdapterState} state
     * @param {Element | null} element
     */
    owns(state, element) {
        return element !== null && (element === state.host || state.root.contains(element));
    }

    adapterNew(context, hostPtr, hostLen) {
        const hostId = this.string(hostPtr, hostLen);
        const host = this.hosts.get(hostId) ?? document.getElementById(hostId);
        if (!host) {
            throw new Error(`accesskit: there is no host element "${hostId}"`);
        }
        const root = this.rootFor(host);
        /** @type {AdapterState} */
        const state = {
            context,
            host,
            root,
            records: new Map(),
            ids: new WeakMap(),
            focus: null,
            left: 0,
            top: 0,
            scaleX: 1,
            scaleY: 1,
            updating: false,
            focusBefore: null,
            focusMoved: false,
        };
        this.adapters.set(context, state);
        host.after(root);
        this.layout(state);
    }

    adapterFree(context) {
        const state = this.adapters.get(context);
        state.updating = true;
        state.root.replaceChildren();
        state.root.remove();
        this.adapters.delete(context);
    }

    elementNew(context, id, tagPtr, tagLen) {
        const state = this.begin(context);
        const element = state.root.ownerDocument.createElement(this.name(tagPtr, tagLen));
        if (element instanceof HTMLInputElement || element instanceof HTMLTextAreaElement) {
            element.spellcheck = false;
            element.setAttribute("autocapitalize", "none");
        }
        if (element instanceof HTMLFormElement) {
            element.noValidate = true;
        }
        state.records.set(id, { element, text: null, value: undefined, bounds: null });
        state.ids.set(element, id);
    }

    elementFree(context, id) {
        const state = this.begin(context);
        const record = state.records.get(id);
        record.element.remove();
        state.records.delete(id);
        state.ids.delete(record.element);
        if (state.focus === record.element) state.focus = null;
    }

    setChildren(context, id, ptr, len) {
        const state = this.begin(context);
        const parent = id === 0 ? state.root : state.records.get(id).element;
        const ids = new Uint32Array(this.memory.buffer, ptr, len);
        let next = parent.firstElementChild;
        for (const childId of ids) {
            const child = state.records.get(childId).element;
            if (child === next) {
                next = next.nextElementSibling;
            } else {
                parent.insertBefore(child, next);
            }
        }
    }

    setAttribute(context, id, namePtr, nameLen, valuePtr, valueLen) {
        const state = this.begin(context);
        state.records.get(id).element.setAttribute(
            this.name(namePtr, nameLen),
            this.string(valuePtr, valueLen),
        );
    }

    removeAttribute(context, id, namePtr, nameLen) {
        const state = this.begin(context);
        state.records.get(id).element.removeAttribute(this.name(namePtr, nameLen));
    }

    setText(context, id, hasText, ptr, len) {
        const state = this.begin(context);
        const record = state.records.get(id);
        if (!hasText) {
            record.text?.remove();
            record.text = null;
            return;
        }
        const text = this.string(ptr, len);
        if (record.text) {
            record.text.data = text;
        } else {
            // Kept ahead of the child elements, which setChildren orders.
            record.text = record.element.ownerDocument.createTextNode(text);
            record.element.prepend(record.text);
        }
    }

    setValue(context, id, ptr, len) {
        const state = this.begin(context);
        const record = state.records.get(id);
        const value = this.string(ptr, len);
        record.value = value;
        if (record.element.value !== value) record.element.value = value;
    }

    setBounds(context, id, hasBounds, x0, y0, x1, y1) {
        const state = this.begin(context);
        const record = state.records.get(id);
        record.bounds = hasBounds ? [x0, y0, x1, y1] : null;
        this.applyBounds(state, record);
    }

    /**
     * @param {AdapterState} state
     * @param {ElementRecord} record
     */
    applyBounds(state, record) {
        const style = record.element.style;
        if (!record.bounds) {
            style.left = style.top = style.width = style.height = "";
            return;
        }
        const [x0, y0, x1, y1] = record.bounds;
        style.left = x0 * state.scaleX + "px";
        style.top = y0 * state.scaleY + "px";
        style.width = Math.max(0, x1 - x0) * state.scaleX + "px";
        style.height = Math.max(0, y1 - y0) * state.scaleY + "px";
    }

    setFocus(context, id) {
        const state = this.begin(context);
        state.focus = id === 0 ? null : state.records.get(id).element;
        state.focusMoved = true;
    }

    updateEnd(context) {
        const state = this.begin(context);
        this.layout(state);

        const active = state.host.ownerDocument.activeElement;
        if (!state.focus) {
            if (state.root.contains(active)) {
                /** @type {HTMLElement} */ (active).blur();
            }
        } else if (active !== state.focus) {
            const hadFocus = state.focusBefore !== null;
            const hasFocus = this.owns(state, active);
            // Focus follows the tree. It also comes back from wherever the
            // browser put it when it took it from an element that was moved,
            // and goes on from the host to the element standing for what has
            // focus in it. Focus that something else gave to another of the
            // adapter's elements is left alone, for the application to follow.
            if (
                (state.focusMoved && (hadFocus || hasFocus)) ||
                (hadFocus && !hasFocus) ||
                active === state.host
            ) {
                this.focusElement(state, state.focus);
            }
        }
        state.updating = false;
    }

    /**
     * @param {AdapterState} state
     * @param {HTMLElement} element
     */
    focusElement(state, element) {
        if (element.ownerDocument.activeElement === element) return;
        const updating = state.updating;
        state.updating = true;
        element.focus({ preventScroll: true });
        state.updating = updating;
    }

    /**
     * Put the root over the host, and work out how the tree's coordinates
     * map to CSS pixels. A canvas host is assumed to use the coordinates of
     * its drawing buffer.
     * @param {AdapterState} state
     */
    layout(state) {
        const host = state.host.getBoundingClientRect();
        const root = state.root.getBoundingClientRect();
        // Correcting the offset works whatever the root is positioned against.
        state.left += host.left - root.left;
        state.top += host.top - root.top;
        const style = state.root.style;
        style.left = state.left + "px";
        style.top = state.top + "px";
        style.width = host.width + "px";
        style.height = host.height + "px";

        let scaleX = 1;
        let scaleY = 1;
        if (state.host instanceof HTMLCanvasElement && state.host.width > 0 && state.host.height > 0) {
            scaleX = host.width / state.host.width;
            scaleY = host.height / state.host.height;
        }
        if (scaleX !== state.scaleX || scaleY !== state.scaleY) {
            state.scaleX = scaleX;
            state.scaleY = scaleY;
            for (const record of state.records.values()) this.applyBounds(state, record);
        }
    }

    /**
     * Browsers have no way to be told that a form was submitted without
     * the page navigating, so this goes through what they look for instead.
     */
    submit(context, id) {
        const state = this.adapters.get(context);
        const element = state.records.get(id).element;
        const form = element instanceof HTMLFormElement
            ? element
            : /** @type {HTMLFormElement | null} */ (element.closest("form"));
        if (!form) return;

        const active = form.ownerDocument.activeElement;
        const updating = state.updating;
        state.updating = true;
        // Some password managers save what a form holds on its submit event.
        form.requestSubmit();
        // Chromium waits for a sign that the submission worked: the form
        // being gone by the time the page has moved on, which for a page
        // that stays loaded is a change to its session history entry.
        // The form does not have to stay gone.
        const visibility = form.style.visibility;
        form.style.visibility = "hidden";
        history.replaceState(history.state, "");
        form.style.visibility = visibility;
        if (active instanceof HTMLElement && form.contains(active)) this.focusElement(state, active);
        state.updating = updating;
    }

    /**
     * @param {Element} host
     * @param {Event} ev
     * @param {number} kind
     */
    onEvent(host, ev, kind) {
        const state = this.stateFor(host);
        // Changes the adapter makes are not news to the application.
        if (!state || state.updating) return;
        const id = state.ids.get(/** @type {Element} */ (ev.target));
        if (id !== undefined) this.dispatch(state, id, kind);
    }

    /**
     * @param {Element} host
     * @param {Event} ev
     */
    onInput(host, ev) {
        const state = this.stateFor(host);
        if (!state || state.updating || /** @type {InputEvent} */ (ev).isComposing) return;
        const id = state.ids.get(/** @type {Element} */ (ev.target));
        const record = id === undefined ? undefined : state.records.get(id);
        if (!record || record.value === undefined) return;
        const value = /** @type {HTMLInputElement} */ (record.element).value;
        if (value !== record.value) this.dispatch(state, id, EVENT_INPUT, value);
    }

    /**
     * @param {AdapterState} state
     * @param {number} id
     * @param {number} kind
     * @param {string} [data]
     * @returns {boolean} whether the application was asked to do something
     */
    dispatch(state, id, kind, data) {
        if (!this.exports) return false;
        let ptr = 0;
        let len = 0;
        if (data) {
            const encoded = utf8Encoder.encode(data);
            len = encoded.length;
            ptr = this.exports.accesskit_web_alloc(len);
            this.bytes(ptr, len).set(encoded);
        }
        return this.exports.accesskit_web_event(state.context, id, kind, ptr, len) !== 0;
    }
}
