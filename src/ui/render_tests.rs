use crate::ui::{panels::output, Theme};

#[test]
fn test_style_heading() {
    let theme = Theme::default();
    let line = output::style_line("# Hello", &theme);
    // Line should be non-empty and not panic
    assert!(!line.spans.is_empty(), "heading line should produce spans");
}

#[test]
fn test_style_bullet() {
    let theme = Theme::default();
    // Should not panic
    let _line = output::style_line("- item", &theme);
}

#[test]
fn test_style_code_fence() {
    let theme = Theme::default();
    // Should not panic
    let _line = output::style_line("```rust", &theme);
}

#[test]
fn test_wrap_empty() {
    let theme = Theme::default();
    let lines = output::wrap_line("", 80, &theme);
    assert_eq!(lines.len(), 1, "empty string should produce exactly one Line");
}

#[test]
fn test_wrap_normal() {
    let theme = Theme::default();
    let lines = output::wrap_line("hello world", 80, &theme);
    assert_eq!(lines.len(), 1, "short text within width should produce one Line");
}
