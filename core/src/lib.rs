//! Experimental independent MAUMIS protocol core; not production security.
#![forbid(unsafe_code)]
pub mod message;
pub mod session;
pub mod policy;

pub mod semantic;

pub mod typed;

pub mod typed_gateway;

pub mod transport;

pub mod checkpoint_storage;

pub mod stored_gateway;

pub mod generation_gateway;

pub mod anchored_gateway;

pub mod file_anchor;

pub mod authenticated_gateway;
