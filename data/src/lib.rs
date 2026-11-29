//! Koma's data source and what it draws. No platform code.

mod ink;
mod source;

pub use source::Koma;

#[allow(clippy::all)]
pub mod shapes {
    include!(concat!(env!("OUT_DIR"), "/shapes.rs"));
}

#[allow(clippy::all)]
pub mod modules {
    include!(concat!(env!("OUT_DIR"), "/modules.rs"));
}
