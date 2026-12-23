// Copyright 2023 The AccessKit Authors. All rights reserved.
// Licensed under the Apache License, Version 2.0 (found in
// the LICENSE-APACHE file) or the MIT license (found in
// the LICENSE-MIT file), at your option.

#![cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]

mod adapter;
#[cfg(target_arch = "wasm32")]
pub use adapter::{Adapter, accesskit_web_alloc, accesskit_web_event};

mod filters;
mod host;
mod node;

#[cfg(test)]
mod tests;
