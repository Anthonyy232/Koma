//! `app.contract`'s shapes as Rust structs (a changed field fails to compile) and its packages' bindings.

fn main() {
    let path = std::path::Path::new("../app.contract");
    contract::build_rust(path).unwrap_or_else(|e| panic!("app.contract: {e}"));
    contract::build_module_rust(path).unwrap_or_else(|e| panic!("app.contract: {e}"));
}
