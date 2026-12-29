"""Lance le jeu avec le piano simulé et vérifie le résultat. Usage : partie_automatique.py <programme>"""

import json
import os
import pathlib
import shutil
import subprocess
import sys
import time

game = os.path.abspath(sys.argv[1])
out = pathlib.Path("verification")
shutil.rmtree(out, ignore_errors=True)
out.mkdir()

errors = []
for name, reglages, args in [
    ("partage", {"audio_mode": "Shared"}, ["precision", "0", "0"]),
    ("exclusif", {"audio_mode": "Exclusive", "piano_sound": True}, ["precision", "1", "0"]),
    ("88-touches", {}, ["laque-noire", "3", "0"]),
]:
    data = out.resolve() / name
    data.mkdir()
    (data / "reglages.json").write_text(json.dumps(reglages))
    p = subprocess.Popen([game, "--bench", *args], env={**os.environ, "RYTHM_GAME_DATA": str(data)})
    if os.name == "nt":
        time.sleep(18)
        capture = (
            "Add-Type -AssemblyName System.Windows.Forms,System.Drawing;"
            "$b=[System.Windows.Forms.Screen]::PrimaryScreen.Bounds;"
            "$i=New-Object System.Drawing.Bitmap $b.Width,$b.Height;"
            "[System.Drawing.Graphics]::FromImage($i).CopyFromScreen(0,0,0,0,$i.Size);"
            f"$i.Save('{data / 'ecran.png'}')"
        )
        subprocess.run(["powershell", "-Command", capture])
    try:
        p.wait(timeout=120)
    except subprocess.TimeoutExpired:
        p.kill()
        errors.append(f"{name} : la partie ne s'est pas terminée")
        continue
    lines = data / "mesures.jsonl"
    if not lines.exists():
        journal = data / "journal.txt"
        errors.append(f"{name} : aucun résultat\n" + (journal.read_text("utf-8") if journal.exists() else ""))
        continue
    m = json.loads(lines.read_text("utf-8").splitlines()[-1])
    print(name, json.dumps(m, ensure_ascii=False, indent=1), flush=True)
    # Les machines de test partagent leur processeur : le piano simulé peut y être un peu en retard.
    if m["score"] < 990_000 or m["erreur_ecart_type_ms"] > 6:
        errors.append(f"{name} : score {m['score']}, écart-type {m['erreur_ecart_type_ms']:.2f} ms")

if errors:
    sys.exit("\n".join(errors))
