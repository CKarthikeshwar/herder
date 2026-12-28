//! Which tool calls are herder's browser tools, and the screenshot a call took.

/// A tool's name without the server it comes from, when that server is herder's:
/// `browser_open` for `mcp__herder__browser_open` or `herder.browser_open`.
fn herder_tool(name: &str) -> Option<&str> {
    let (server, tool) = if let Some(at) = name.rfind("__") {
        (&name[..at], &name[at + 2..])
    } else if let Some(at) = name.rfind(['.', '/']) {
        (&name[..at], &name[at + 1..])
    } else {
        ("herder", name)
    };
    server.contains("herder").then_some(tool)
}

/// Whether a tool call is one of herder's browser tools.
pub fn is_browser_tool(name: &str) -> bool {
    herder_tool(name).is_some_and(|tool| tool.starts_with("browser_"))
}

/// The number of the screenshot a `browser_screenshot` call's output names: "Screenshot 3 of
/// the page."
pub fn shot_number(name: &str, output: &str) -> Option<u32> {
    if herder_tool(name) != Some("browser_screenshot") {
        return None;
    }
    let rest = output.trim_start().strip_prefix("Screenshot ")?;
    let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
    digits.parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn browser_tools() {
        assert!(is_browser_tool("mcp__herder__browser_open"));
        assert!(is_browser_tool("herder.browser_click"));
        assert!(!is_browser_tool("Bash"));
        assert!(!is_browser_tool("mcp__other__browser_open"));
    }

    #[test]
    fn screenshot_numbers() {
        assert_eq!(shot_number("mcp__herder__browser_screenshot", "Screenshot 12 of the page."), Some(12));
        assert_eq!(shot_number("mcp__herder__browser_screenshot", "Screenshot of the page."), None);
        assert_eq!(shot_number("mcp__herder__browser_open", "Screenshot 2 of the page."), None);
    }
}
