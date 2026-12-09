mod ink;
mod source;

pub use source::Koma;

pub mod shapes {
    include!(concat!(env!("OUT_DIR"), "/shapes.rs"));
}

pub mod modules {
    include!(concat!(env!("OUT_DIR"), "/modules.rs"));
}
