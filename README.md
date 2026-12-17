# Rusty

Rusty is a deliberately small, free desktop browser written in Rust. It has one
window, one address bar, back/forward/reload controls, and no ads in its own UI,
telemetry, account, extensions, or background services.

Web pages are rendered by the operating system's WebView: WebView2 on Windows,
WebKit on macOS, and WebKitGTK on Linux. Rusty does not download a separate
browser engine. Websites and search results can still display their own ads or
trackers; Rusty does not currently include an ad-blocking filter.

## Run

Install the stable Rust toolchain, then run:

```sh
cargo run
```

You can open a page directly with `cargo run -- https://example.com`.
Production builds use the smaller optimized profile:

```sh
cargo build --release
```

Building on Windows requires the free WebView2 Runtime and Visual Studio Build
Tools with the C++ workload and Windows SDK. macOS uses the system WebKit.
Linux requires GTK 3 and WebKitGTK development libraries; child webviews are
supported on X11.

## Download a Windows build

The GitHub Actions workflow tests and builds the Windows executable on pushes,
pull requests, or when started manually. If the executable builds, the workflow
uploads it even when a test fails; the run still remains marked as failed. Open
the repository's **Actions** tab, select **Build Windows executable**, and
download the `rusty-windows-x64` artifact. Extract the ZIP and launch
`rusty-browser.exe`; Rust does not need to be installed to run it. Windows must
have the free WebView2 Runtime available.

Cookies and other WebView data are stored in the user's application-data
directory. The app itself sends no telemetry; normal network requests are made
to sites the user visits and to DuckDuckGo when a search term is entered.

## License

The Rusty application code is licensed under MIT. Its dependencies retain their
own licenses.
