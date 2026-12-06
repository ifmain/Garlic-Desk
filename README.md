# Garlic Desk

Garlic Desk is a native remote-assistance application based on [MimoDesk](https://github.com/mesutde/mimodesk). The Windows application can host and view a session. The host approves each connection, and view-only access excludes input, clipboard exchange, and file operations.

## Connect

- On the same network, share the `GD-XXXX-XXXX-XXXX-XXXX-XXXX` code. A known peer can also be found by its code on another network.
- For a first connection across networks, share the full address. The address identifies the host's Iroh key. Compare it with the host if you receive it through an unfamiliar channel.
- The host sees the incoming request and decides whether to approve it. Set an additional connection password in Settings if needed.

## Transport

Iroh authenticates the peer and encrypts the QUIC connection. A relay forwards encrypted packets. It can observe endpoint and timing metadata. A host's code is derived from the first 80 bits of its public key. Candidate keys returned by discovery must match that code. Garlic Desk requires its own ALPN and explicit approval before opening a screen, clipboard, file, or input channel.

The application tries direct peer connectivity. The default Iroh relay network assists when direct connectivity fails. Operators can select a self-hosted Iroh relay by setting `GARLIC_DESK_RELAY_URL` to its HTTPS URL on both devices. Set `GARLIC_DESK_PROXY_URL` to an HTTP CONNECT proxy address to carry Iroh's HTTP transport through it. For example, an active Garlic local proxy can provide `http://127.0.0.1:10888`. Direct UDP connectivity remains available when the HTTP transport uses a proxy.

## Build on Windows

Install Node.js, Rust, and the [Tauri Windows prerequisites](https://v2.tauri.app/start/prerequisites/). Then run `npm ci` followed by `npm run tauri:build -- --bundles nsis`. The installer is written to `src-tauri/target/release/bundle/nsis`.

Android hosting, on-screen guidance, and the T2 relay deployment are separate pending work. See the [upstream repository](https://github.com/mesutde/mimodesk) for the original MimoDesk notes. The project is distributed under [MIT](LICENSE).
