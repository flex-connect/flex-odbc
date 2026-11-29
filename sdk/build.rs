fn main() {
    // The .def is watched so edits to the export contract re-run the build.
    println!("cargo:rerun-if-changed=flex_odbc.def");
    println!("cargo:rerun-if-changed=build.rs");

    // On x64 MSVC, rustc builds the cdylib's export table from the
    // `#[unsafe(no_mangle)] extern "system"` entrypoints and emits its own
    // `/DEF:` file. Passing `flex_odbc.def` as an additional `/DEF:` makes the
    // linker see two definitions and fail (LNK1104).
    //
    // `sdk/flex_odbc.def` therefore stays in the tree as the authoritative
    // export contract, verified by `scripts/test.ps1` with dumpbin. When 32-bit
    // support is added it becomes load-bearing: `extern "system"` produces
    // decorated names there and the .def must carry the aliases.
}
