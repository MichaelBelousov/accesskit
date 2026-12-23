# AccessKit web adapter

This is the web adapter for [AccessKit](https://accesskit.dev/). It exposes an AccessKit accessibility tree as DOM elements laid over the element the application draws to, typically a `<canvas>`.

Text inputs become real `<input>` and `<textarea>` elements, so the browser's own features work with them: password managers, autofill and virtual keyboards. Everything else becomes a `<div>` with the matching ARIA role and properties.

## Usage

The adapter does not use `wasm-bindgen`, so it works in any WebAssembly module, whatever language the rest of it is written in. Its DOM operations are done by `js/accesskit_web.js`, which has to be loaded by the page:

```js
import { AccessKitWeb } from "./accesskit_web.js";

const accesskit = new AccessKitWeb();
const { instance } = await WebAssembly.instantiateStreaming(fetch("app.wasm"), {
    accesskit_web: accesskit.imports,
    // the application's other imports
});
accesskit.attach(instance);
accesskit.setHost("main", document.querySelector("canvas"));
```

The module has to export its `memory`, and the `accesskit_web_alloc` and `accesskit_web_event` functions of this crate. The application then creates an `Adapter` with the name given to `setHost`, or with the ID of the host element.

## What the application has to do

- The bounds of nodes are in the coordinates of the host. For a canvas, those are the coordinates of its drawing buffer.
- The element for the focused node has the keyboard focus, not the host. Keyboard events bubble from it to `accesskit.rootFor(host)`, where the page can listen for them.
- The application stays in charge of text. Typing into an input has to be cancelled by the page in `beforeinput` and applied by the application, which updates the node's value. What the browser changes regardless, by filling in a saved password for instance, arrives as an `Action::SetValue` request.
- The tree must not contain the text of a `Role::PasswordInput`, so that is given to the adapter with `Adapter::set_password_value`.
- Browsers offer to save a password once the form it is in has been submitted. `Adapter::form_submitted` says that this happened.
