# Arc in an editor

`arc lsp` speaks the Language Server Protocol over stdin and stdout. It reads the text with the same code as `arc verify`, so a message and its fix are the same in both. Clashes and the strength, flow, making and toolpath checks run when you save.

Commands on this page run from the top of a clone of this repository, with `arc` on your `PATH`.

## Neovim 0.11 or later

```lua
vim.filetype.add({ extension = { arcl = "arcl", arql = "arql" } })
vim.lsp.config("arc", { cmd = { "arc", "lsp" }, filetypes = { "arcl", "arql" }, root_markers = { ".git" } })
vim.lsp.enable("arc")
```

## VS Code

```sh
cd tools/vscode
bun install
bun run package
code --install-extension arc-0.1.0.vsix
```

Set `arc.path` when `arc` is not on your `PATH`.

## Any other client

Run `arc lsp` for `.arcl` and `.arql` files. A jump into the built-in library opens a copy under `~/.cache/arc`; changing that copy changes nothing.
