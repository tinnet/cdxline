# cdxline

A native [Codex CLI](https://github.com/openai/codex) status line with the layout and muted Monokai Pro palette of [ccline](https://github.com/tinnet/ccline).

```text
Astra (medium) | ✚ tinnet/wowf | main* | 33%/1M ctx | 50%/5h 84%/7d ↻1h20m | ~$0.12
```

## Install

With [mise](https://mise.jdx.dev) on Linux or macOS:

```sh
mise use -g github:tinnet/cdxline
codex mcp add cdxline -- "$(mise which cdxline)"
```

Alternatively, build from a checkout with a current stable Rust toolchain:

```sh
cargo install --locked --path .
codex mcp add cdxline -- cdxline
```

Start a new Codex session. Open `/statusline`, choose **Choose a status line provider**, then **cdxline**.
To set it directly, add this key to the existing `[tui]` section of `~/.codex/config.toml`:

```toml
[tui]
status_line_provider = { server = "cdxline", tool = "statusline" }
```

Codex runs the command on the app-server host. If you registered a version-specific executable path, update the registration after upgrading. Restart the server to load the new binary.
To uninstall, choose **Default status line** and run `codex mcp remove cdxline`.

## Reading the footer

- Model and reasoning effort come from the active thread.
- The mark uses the same FNV-1a hash of the repository directory name as ccline. The path shows the last two components of the current directory.
- A star after the branch means there are staged, unstaged, or untracked changes. Submodule changes are excluded.
- Context shows the percentage used and the size of the window.
- Five-hour and weekly limits show usage. They turn yellow at 50% and red at 80%. A red limit shows the time to reset when available.
- The final amount is Codex's estimated thread cost in USD. Missing usage and cost fields are omitted.

## Implementation

One persistent Rust process reads newline-delimited JSON-RPC over stdio. It advertises a statusline entrypoint on `tools/list` and reads the snapshot from `params._meta["com.openai/codex-statusline-state"]` on each `resources/read`. The response contains a version 1 Codex UI tree with styled text and compact wrapping.

The server keeps one libgit2 repository handle and checks the working tree on every refresh. It runs locally without shell commands, Claude Code, or a network service. Customize the layout in [src/footer.rs](src/footer.rs).

## Development

```sh
mise run test
mise run lint
mise run build
mise run bench
```

The benchmark measures 500 sequential resource reads over stdio in the current checkout after one warm-up read, including client-side JSON decoding.
