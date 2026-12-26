//! Reads the history of a Git repository and counts its lines of code.
//!
//! The same code runs in the terminal and in the browser, so it knows nothing
//! about files, threads or time zones.

pub mod compare;
pub mod data;
pub mod diff;
pub mod garden;
pub mod history;
pub mod languages;
pub mod marks;
pub mod model;
pub mod packs;
pub mod picture;
pub mod report;
mod scene;
mod tree;
pub mod unpack;
pub mod window;
