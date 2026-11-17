"""Janela de aviso ao aluno em tkinter (como o protótipo atual)."""
import tkinter as tk

raiz = tk.Tk()
raiz.title("Avaliação monitorada — Atalaia")
quadro = tk.Frame(raiz, padx=22, pady=18)
quadro.pack()
tk.Label(quadro, text="Este computador está sendo monitorado", font=("Helvetica", 14, "bold")).pack(anchor="w")
tk.Label(quadro, text="Olá, Ana Beatriz · 20231094040\nProgramação Web · até 14:30", justify="left").pack(anchor="w", pady=8)
tk.Button(quadro, text="Estou ciente", command=raiz.destroy).pack(anchor="e")
raiz.after(200, lambda: print("pronto", flush=True))
raiz.mainloop()
