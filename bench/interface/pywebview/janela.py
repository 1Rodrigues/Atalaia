"""Painel aberto numa janela nativa com pywebview (WebKitGTK no Linux, WebView2 no Windows)."""
import sys

import webview

webview.create_window("Atalaia", sys.argv[1], width=1280, height=800)
webview.start()
