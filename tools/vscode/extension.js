const { workspace } = require("vscode");
const { LanguageClient } = require("vscode-languageclient/node");

let client;

exports.activate = () => {
  const command = workspace.getConfiguration("arc").get("path", "arc");
  const languages = ["arcl", "arql"];
  client = new LanguageClient(
    "arc",
    "Arc",
    { command, args: ["lsp"] },
    { documentSelector: languages.map((language) => ({ scheme: "file", language })) },
  );
  return client.start();
};

exports.deactivate = () => client?.stop();
