const { workspace } = require("vscode");
const { LanguageClient } = require("vscode-languageclient/node");

let client;

exports.activate = () => {
  const command = workspace.getConfiguration("arc").get("path", "arc");
  client = new LanguageClient(
    "arc",
    "Arc",
    { command, args: ["lsp"] },
    { documentSelector: [{ scheme: "file", language: "arcl" }] },
  );
  return client.start();
};

exports.deactivate = () => client?.stop();
