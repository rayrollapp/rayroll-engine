use serde_json::json;
pub mod common;
use std::fs;
use velora::{Renderer, Scene};

#[cfg(unix)]
#[test]
fn invalid_argument_is_a_json_error() {
    use std::{ffi::OsStr, os::unix::ffi::OsStrExt};

    let result = common::cli()
        .arg("check")
        .arg(OsStr::from_bytes(b"\xff"))
        .output()
        .unwrap();
    assert!(!result.status.success());
    let error: serde_json::Value = serde_json::from_slice(&result.stderr).unwrap();
    assert_eq!(error["ok"], false);
}
