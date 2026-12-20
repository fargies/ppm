/*
 ** Copyright (C) 2025 Sylvain Fargier
 **
 ** This software is provided 'as-is', without any express or implied
 ** warranty.  In no event will the authors be held liable for any damages
 ** arising from the use of this software.
 **
 ** Permission is granted to anyone to use this software for any purpose,
 ** including commercial applications, and to alter it and redistribute it
 ** freely, subject to the following restrictions:
 **
 ** 1. The origin of this software must not be misrepresented; you must not
 **    claim that you wrote the original software. If you use this software
 **    in a product, an acknowledgment in the product documentation would be
 **    appreciated but is not required.
 ** 2. Altered source versions must be plainly marked as such, and must not be
 **    misrepresented as being the original software.
 ** 3. This notice may not be removed or altered from any source distribution.
 **
 ** Created on: 2025-12-22T22:55:22
 ** Author: Sylvain Fargier <fargier.sylvain@gmail.com>
 */

use std::{
    env::{current_dir, current_exe},
    io::IsTerminal,
    path::PathBuf,
    sync::{Arc, atomic::AtomicBool},
};

pub mod serde_utils;
pub use serde_utils::{InnerRef, LoadFromFile, wrap_map_iterator};

pub mod poller;

pub mod signal;

pub mod libc;

pub mod serializers;

mod lazy_bool;
pub use lazy_bool::LazyBool;

mod globset;
pub use globset::GlobSet;

pub mod debug;

mod buffer;
pub use buffer::Buffer;

pub mod tracing_utils;

pub mod slices;

pub mod pre_json;

pub mod option_box;
pub use option_box::OptionBoxTrait;

pub mod monotonic;

#[cfg(test)]
pub mod test_utils;
#[cfg(test)]
pub(crate) use test_utils::{kill_on_drop, wait_for};

#[cfg(test)]
mod mktemp;

#[cfg(test)]
pub use mktemp::MkTemp;

pub static IS_OUT_COLORED: LazyBool = LazyBool::new(|| {
    AtomicBool::new(
        std::io::stdout().is_terminal() && !std::env::var("NO_COLOR").is_ok_and(|v| !v.is_empty()),
    )
});

pub fn find_ppm_tool(name: &str) -> Option<PathBuf> {
    match current_exe()
        .ok()
        .and_then(|mut path| {
            path.set_file_name(name);
            if path.exists() { Some(path) } else { None }
        })
        .or_else(|| {
            current_dir()
                .ok()
                .map(|path| path.join("target/debug").join(name))
                .filter(|p| p.exists())
        })
        .or_else(|| {
            current_dir()
                .ok()
                .map(|path| path.join("target/release").join(name))
                .filter(|p| p.exists())
        }) {
        ret @ Some(_) => ret,
        None => {
            tracing::error!("tool not found: {name}");
            #[cfg(test)]
            tracing::error!("invoke `cargo build` to compile {name} before running tests");
            None
        }
    }
}

pub struct OnDrop<T>(Option<T>)
where
    T: FnOnce();

impl<T> OnDrop<T>
where
    T: FnOnce(),
{
    pub fn new(fun: T) -> Self {
        Self(Some(fun))
    }

    #[allow(dead_code)]
    pub fn deactivate(self) {
        let mut this = self;
        this.0.take();
    }
}

impl<T> Drop for OnDrop<T>
where
    T: FnOnce(),
{
    fn drop(&mut self) {
        if let Some(callback) = self.0.take() {
            callback()
        }
    }
}

/// Convenience trait to pass `Arc<T>|T|&Arc<T>` as an argument
pub trait IntoArc<T> {
    fn into_arc(self) -> Arc<T>;
}

impl<T> IntoArc<T> for Arc<T> {
    fn into_arc(self) -> Arc<T> {
        self
    }
}

impl<T> IntoArc<T> for &Arc<T> {
    fn into_arc(self) -> Arc<T> {
        Arc::clone(self)
    }
}

impl<T> IntoArc<T> for T {
    fn into_arc(self) -> Arc<T> {
        Arc::new(self)
    }
}

/// Add `then`/`then_mut` on any type
///
/// Convenient to configure/setup objects after construction
pub trait Chain {
    fn then<F>(self, fun: F) -> Self
    where
        F: FnOnce(&Self);
    fn then_mut<F>(self, fun: F) -> Self
    where
        F: FnOnce(&mut Self);
}

impl<T> Chain for T {
    fn then<F>(self, fun: F) -> Self
    where
        F: FnOnce(&Self),
    {
        fun(&self);
        self
    }

    fn then_mut<F>(mut self, fun: F) -> Self
    where
        F: FnOnce(&mut Self),
    {
        fun(&mut self);
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn on_drop() {
        let mut counter = 0;
        {
            let _guard = OnDrop::new(|| counter += 1);
        }
        assert_eq!(counter, 1);

        {
            let guard = OnDrop::new(|| counter += 1);
            guard.deactivate();
        }
        assert_eq!(counter, 1);
    }

    #[test]
    fn chain() {
        assert_eq!(
            13,
            12u32
                .then_mut(|value| *value += 1)
                .then(|value| println!("value : {value}"))
        );
    }

    #[test]
    fn ppm_tool() {
        assert!(find_ppm_tool("ppm-launcher").is_some());
    }
}
