//! Transfer policy and session state. No native toolkit, filesystem or wire protocol.
mod core;

pub use core::{Core, FileImport, Observer};

#[cfg(test)]
mod tests;
