//! Session synthesis for the load-perf and fork bench tests.
//!
//! This module lives in `markd-ai-shell` (feature `test-support`) rather than `markd-ai-test-support`.
//! Synthesis drives the real `JsonlStorageAdapter`, so the reverse dependency would be circular.

pub mod synth;
