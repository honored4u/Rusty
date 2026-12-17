#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

use std::{env, error::Error, fs, path::PathBuf};

use serde::Deserialize;
use tao::{
    dpi::LogicalSize,
    event::{Event, WindowEvent},
    event_loop::{ControlFlow, EventLoopBuilder},
    window::WindowBuilder,
};
use wry::{
    dpi::{LogicalPosition, LogicalSize as WebViewLogicalSize},
    Rect, WebContext, WebView, WebViewBuilder,
};

const TOOLBAR_HEIGHT: f64 = 48.0;
const START_PAGE: &str = "about:blank";

const TOOLBAR_HTML: &str = r#"<!doctype html>
<html lang="en">
<head>
  <meta charset="utf-8">
  <meta name="viewport" content="width=device-width, initial-scale=1">
  <style>
    :root {
      color-scheme: light dark;
      font: 14px "Segoe UI", system-ui, sans-serif;
      background: #f5f6f8;
      color: #202124;
    }
    * { box-sizing: border-box; }
    html, body { width: 100%; height: 100%; margin: 0; overflow: hidden; }
    body { display: flex; align-items: center; gap: 8px; padding: 7px 10px; }
    button {
      width: 34px; height: 34px; flex: 0 0 34px; border: 0; border-radius: 8px;
      background: transparent; color: inherit; font: 20px/1 "Segoe UI", sans-serif;
      cursor: pointer;
    }
    button:hover { background: rgba(127, 127, 127, .16); }
    button:active { background: rgba(127, 127, 127, .28); }
    button:focus-visible, input:focus-visible { outline: 2px solid #3978e8; outline-offset: 1px; }
    #address {
      min-width: 0; width: 100%; height: 34px; padding: 0 13px; border: 1px solid #d4d7dd;
      border-radius: 10px; background: #fff; color: #202124; font: inherit;
    }
    #status { width: 18px; flex: 0 0 18px; color: #b42318; text-align: center; }
    @media (prefers-color-scheme: dark) {
      :root { background: #202124; color: #e8eaed; }
      #address { border-color: #4b4d52; background: #303134; color: #e8eaed; }
    }
  </style>
</head>
<body>
  <button id="back" title="Back" aria-label="Back">‹</button>
  <button id="forward" title="Forward" aria-label="Forward">›</button>
  <button id="reload" title="Reload" aria-label="Reload">↻</button>
  <input id="address" type="text" spellcheck="false" autocomplete="off"
         aria-label="Search or enter address" placeholder="Search or enter address">
  <span id="status" aria-live="polite" title=""></span>
  <script>
    const address = document.getElementById("address");
    const status = document.getElementById("status");
    const send = (action, value) => {
      window.ipc.postMessage(JSON.stringify({ action, value }));
    };
    document.getElementById("back").addEventListener("click", () => send("back"));
    document.getElementById("forward").addEventListener("click", () => send("forward"));
    document.getElementById("reload").addEventListener("click", () => send("reload"));
    address.addEventListener("keydown", event => {
      if (event.key === "Enter") {
        send("navigate", address.value);
        address.blur();
      }
      if (event.key === "Escape") {
        address.value = "";
        address.blur();
      }
    });
    window.setAddress = value => {
      if (document.activeElement !== address) {
        address.value = value === "about:blank" ? "" : value;
      }
    };
    window.showError = message => {
      status.textContent = message ? "!" : "";
      status.title = message || "";
    };
  </script>
</body>
</html>"#;

#[derive(Debug)]
enum BrowserEvent {
    Navigate(String),
    Back,
    Forward,
    Reload,
    AddressChanged(String),
    TitleChanged(String),
    ShowError(String),
}

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
enum ToolbarMessage {
    Navigate { value: String },
    Back,
    Forward,
    Reload,
}

fn main() -> Result<(), Box<dyn Error>> {
    let data_dir = browser_data_dir();
    fs::create_dir_all(&data_dir)?;
    let mut web_context = WebContext::new(Some(data_dir));

    let event_loop = EventLoopBuilder::<BrowserEvent>::with_user_event().build();
    let proxy = event_loop.create_proxy();
    let window = WindowBuilder::new()
        .with_title("Rusty")
        .with_inner_size(LogicalSize::new(1120.0, 760.0))
        .with_min_inner_size(LogicalSize::new(560.0, 360.0))
        .build(&event_loop)?;

    let initial_url = env::args()
        .nth(1)
        .map(|input| normalize_input(&input))
        .transpose()?
        .unwrap_or_else(|| START_PAGE.to_owned());

    let initial_size = window.inner_size().to_logical::<f64>(window.scale_factor());
    let initial_bounds = view_bounds(initial_size.width, initial_size.height);

    let page_proxy = proxy.clone();
    let title_proxy = proxy.clone();
    let new_window_proxy = proxy.clone();
    let page_builder = WebViewBuilder::new()
        .with_web_context(&mut web_context)
        .with_bounds(initial_bounds.1)
        .with_url(initial_url)
        .with_autoplay(false)
        .with_navigation_handler(move |url| {
            if is_allowed_navigation(&url) {
                let _ = page_proxy.send_event(BrowserEvent::AddressChanged(url.to_owned()));
                true
            } else {
                false
            }
        })
        .with_new_window_req_handler(move |url| {
            if is_allowed_navigation(&url) {
                let _ = new_window_proxy.send_event(BrowserEvent::Navigate(url.to_owned()));
            }
            false
        })
        .with_document_title_changed_handler(move |title| {
            let _ = title_proxy.send_event(BrowserEvent::TitleChanged(title));
        });
    let page_view = page_builder.build_as_child(&window)?;

    let toolbar_proxy = proxy.clone();
    let toolbar_builder = WebViewBuilder::new()
        .with_bounds(initial_bounds.0)
        .with_html(TOOLBAR_HTML)
        .with_incognito(true)
        .with_ipc_handler(move |request| {
            match serde_json::from_str::<ToolbarMessage>(request.body()) {
                Ok(ToolbarMessage::Navigate { value }) => {
                    let _ = toolbar_proxy.send_event(BrowserEvent::Navigate(value));
                }
                Ok(ToolbarMessage::Back) => {
                    let _ = toolbar_proxy.send_event(BrowserEvent::Back);
                }
                Ok(ToolbarMessage::Forward) => {
                    let _ = toolbar_proxy.send_event(BrowserEvent::Forward);
                }
                Ok(ToolbarMessage::Reload) => {
                    let _ = toolbar_proxy.send_event(BrowserEvent::Reload);
                }
                Err(_) => {
                    let _ = toolbar_proxy.send_event(BrowserEvent::ShowError(
                        "The browser toolbar sent an invalid command.".to_owned(),
                    ));
                }
            }
        });
    let toolbar_view = toolbar_builder.build_as_child(&window)?;

    event_loop.run(move |event, _, control_flow| {
        *control_flow = ControlFlow::Wait;

        match event {
            Event::WindowEvent {
                event: WindowEvent::CloseRequested,
                ..
            } => *control_flow = ControlFlow::Exit,
            Event::WindowEvent {
                event: WindowEvent::Resized(size),
                ..
            } => {
                let logical_size = size.to_logical::<f64>(window.scale_factor());
                let (toolbar_bounds, page_bounds) =
                    view_bounds(logical_size.width, logical_size.height);
                if let Err(error) = page_view.set_bounds(page_bounds) {
                    eprintln!("Could not resize page view: {error}");
                }
                if let Err(error) = toolbar_view.set_bounds(toolbar_bounds) {
                    eprintln!("Could not resize toolbar: {error}");
                }
            }
            Event::UserEvent(BrowserEvent::Navigate(input)) => match normalize_input(&input) {
                Ok(url) => {
                    let _ = toolbar_view.evaluate_script("window.showError('')");
                    if let Err(error) = page_view.load_url(&url) {
                        show_error(&toolbar_view, &error.to_string());
                    }
                }
                Err(error) => show_error(&toolbar_view, &error),
            },
            Event::UserEvent(BrowserEvent::Back) => {
                if let Err(error) = page_view.evaluate_script("history.back()") {
                    show_error(&toolbar_view, &error.to_string());
                }
            }
            Event::UserEvent(BrowserEvent::Forward) => {
                if let Err(error) = page_view.evaluate_script("history.forward()") {
                    show_error(&toolbar_view, &error.to_string());
                }
            }
            Event::UserEvent(BrowserEvent::Reload) => {
                if let Err(error) = page_view.reload() {
                    show_error(&toolbar_view, &error.to_string());
                }
            }
            Event::UserEvent(BrowserEvent::AddressChanged(url)) => {
                if let Ok(value) = serde_json::to_string(&url) {
                    let script = format!("window.setAddress({value})");
                    if let Err(error) = toolbar_view.evaluate_script(&script) {
                        eprintln!("Could not update address bar: {error}");
                    }
                }
            }
            Event::UserEvent(BrowserEvent::TitleChanged(title)) => {
                let title = if title.trim().is_empty() {
                    "Rusty".to_owned()
                } else {
                    format!("{title} — Rusty")
                };
                window.set_title(&title);
            }
            Event::UserEvent(BrowserEvent::ShowError(message)) => {
                show_error(&toolbar_view, &message);
            }
            _ => {}
        }
    });
}

fn view_bounds(width: f64, height: f64) -> (Rect, Rect) {
    let toolbar_height = height.max(0.0).min(TOOLBAR_HEIGHT);
    let page_height = (height - toolbar_height).max(0.0);
    (
        Rect {
            position: LogicalPosition::new(0.0, 0.0).into(),
            size: WebViewLogicalSize::new(width.max(0.0), toolbar_height).into(),
        },
        Rect {
            position: LogicalPosition::new(0.0, toolbar_height).into(),
            size: WebViewLogicalSize::new(width.max(0.0), page_height).into(),
        },
    )
}

fn show_error(toolbar: &WebView, message: &str) {
    if let Ok(message) = serde_json::to_string(message) {
        let script = format!("window.showError({message})");
        if let Err(error) = toolbar.evaluate_script(&script) {
            eprintln!("Could not display browser error: {error}");
        }
    }
}

fn browser_data_dir() -> PathBuf {
    #[cfg(target_os = "windows")]
    {
        if let Some(path) = env::var_os("LOCALAPPDATA") {
            return PathBuf::from(path).join("Rusty").join("BrowserData");
        }
    }

    #[cfg(target_os = "macos")]
    {
        if let Some(path) = env::var_os("HOME") {
            return PathBuf::from(path)
                .join("Library")
                .join("Application Support")
                .join("Rusty");
        }
    }

    #[cfg(target_os = "linux")]
    {
        if let Some(path) = env::var_os("XDG_DATA_HOME") {
            return PathBuf::from(path).join("rusty");
        }
        if let Some(path) = env::var_os("HOME") {
            return PathBuf::from(path)
                .join(".local")
                .join("share")
                .join("rusty");
        }
    }

    env::temp_dir().join("rusty-browser-data")
}

fn normalize_input(input: &str) -> Result<String, String> {
    let input = input.trim();
    if input.is_empty() {
        return Err("Enter a web address or search term.".to_owned());
    }
    if input.eq_ignore_ascii_case("about:blank") {
        return Ok(START_PAGE.to_owned());
    }

    if let Some((scheme, _)) = input.split_once("://") {
        if scheme.eq_ignore_ascii_case("http") || scheme.eq_ignore_ascii_case("https") {
            return Ok(input.to_owned());
        }
        return Err("Only HTTP and HTTPS addresses are supported.".to_owned());
    }

    if input.chars().any(char::is_whitespace) || !looks_like_host(input) {
        return Ok(format!("https://duckduckgo.com/?q={}", encode_query(input)));
    }

    let scheme = if is_local_address(input) {
        "http"
    } else {
        "https"
    };
    Ok(format!("{scheme}://{input}"))
}

fn looks_like_host(input: &str) -> bool {
    let authority = input.split('/').next().unwrap_or_default();
    authority.eq_ignore_ascii_case("localhost")
        || authority.to_ascii_lowercase().starts_with("localhost:")
        || authority.starts_with("127.")
        || authority.starts_with("[::1]")
        || authority.contains('.')
}

fn is_local_address(input: &str) -> bool {
    if input.starts_with("[::1]") {
        return true;
    }

    let host = input
        .split('/')
        .next()
        .unwrap_or_default()
        .split(':')
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase();

    host == "localhost"
        || host == "[::1]"
        || host.starts_with("127.")
        || host.starts_with("10.")
        || host.starts_with("192.168.")
        || (host.starts_with("172.")
            && host
                .split('.')
                .nth(1)
                .and_then(|octet| octet.parse::<u8>().ok())
                .is_some_and(|octet| (16..=31).contains(&octet)))
}

fn is_allowed_navigation(url: &str) -> bool {
    url.eq_ignore_ascii_case(START_PAGE)
        || url
            .get(..7)
            .is_some_and(|prefix| prefix.eq_ignore_ascii_case("http://"))
        || url
            .get(..8)
            .is_some_and(|prefix| prefix.eq_ignore_ascii_case("https://"))
}

fn encode_query(query: &str) -> String {
    let mut encoded = String::with_capacity(query.len());
    for byte in query.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                encoded.push(byte as char);
            }
            b' ' => encoded.push('+'),
            _ => encoded.push_str(&format!("%{byte:02X}")),
        }
    }
    encoded
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_web_addresses_and_searches() {
        assert_eq!(
            normalize_input("  example.com  ").unwrap(),
            "https://example.com"
        );
        assert_eq!(
            normalize_input("localhost:3000").unwrap(),
            "http://localhost:3000"
        );
        assert_eq!(
            normalize_input("rust browser").unwrap(),
            "https://duckduckgo.com/?q=rust+browser"
        );
        assert_eq!(normalize_input("about:blank").unwrap(), "about:blank");
    }

    #[test]
    fn encodes_search_queries_as_utf8() {
        assert_eq!(encode_query("rust & tea"), "rust+%26+tea");
        assert_eq!(encode_query("café"), "caf%C3%A9");
    }

    #[test]
    fn only_allows_web_navigation_schemes() {
        assert!(is_allowed_navigation("https://example.com"));
        assert!(is_allowed_navigation("HTTP://localhost"));
        assert!(is_allowed_navigation("about:blank"));
        assert!(!is_allowed_navigation("javascript:alert(1)"));
        assert!(!is_allowed_navigation("file:///etc/passwd"));
    }

    #[test]
    fn blocks_non_web_schemes_in_address_bar() {
        assert!(normalize_input("file:///private.txt").is_err());
        assert!(normalize_input("ftp://example.com").is_err());
    }

    #[test]
    fn chooses_http_for_private_network_hosts() {
        assert_eq!(
            normalize_input("192.168.1.1").unwrap(),
            "http://192.168.1.1"
        );
        assert_eq!(normalize_input("[::1]:3000").unwrap(), "http://[::1]:3000");
        assert_eq!(normalize_input("172.20.0.2").unwrap(), "http://172.20.0.2");
        assert_eq!(normalize_input("172.40.0.2").unwrap(), "https://172.40.0.2");
    }
}
