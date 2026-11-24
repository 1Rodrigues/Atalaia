// Painel aberto numa janela Electron (Chromium + Node embutidos).
const { app, BrowserWindow } = require("electron");
app.whenReady().then(() => {
  const janela = new BrowserWindow({ width: 1280, height: 800, title: "Atalaia" });
  janela.loadURL(process.argv[process.argv.length - 1]);
});
app.on("window-all-closed", () => app.quit());
