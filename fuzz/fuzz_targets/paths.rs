#![no_main]
#[allow(dead_code)]
#[path = "../../src/paths.rs"]
mod paths;
use libfuzzer_sys::fuzz_target;
use std::path::{Component, Path};

fuzz_target!(|input: &str| {
    if paths::validate(input).is_ok() {
        assert!(!input.is_empty());
        assert!(!input.contains(['\\', ':', '\0']));
        assert!(
            Path::new(input)
                .components()
                .all(|p| matches!(p, Component::Normal(_)))
        );
        assert!(
            !input
                .split('/')
                .any(|s| s.is_empty() || s.ends_with('.') || s.ends_with(' '))
        );
    }
});
