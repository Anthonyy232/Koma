//! A changed contract field fails to compile.

fn main() {
    let path = std::path::Path::new("../app.contract");
    contract::build_rust(path).unwrap_or_else(|e| panic!("app.contract: {e}"));
    contract::build_module_rust(path).unwrap_or_else(|e| panic!("app.contract: {e}"));
}
