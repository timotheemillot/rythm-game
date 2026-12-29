# Rythm Game

Jeu de rythme pour Windows qui se joue avec un vrai piano MIDI/USB. Les notes tombent vers le clavier, tu joues les vraies touches, et ton timing fait ton score.

![Une partie sur 88 touches](docs/capture.png)

## Jouer

1. Ouvre la [dernière vérification réussie](https://github.com/timotheemillot/rythm-game/actions/workflows/windows.yml?query=is%3Asuccess), télécharge `rythm-game-windows` en bas de la page, décompresse et lance `rythm-game.exe`. Il n'y a rien à installer.
2. Branche ton piano en USB et allume-le. Son nom apparaît en haut à droite, même si tu le branches après avoir lancé le jeu.
3. Commence par **Test de précision** : à la fin, le jeu propose de corriger ton décalage (touche C).

Windows peut afficher un avertissement, car le programme n'est pas signé : « Informations complémentaires », puis « Exécuter quand même ».

| Touche | Effet |
|---|---|
| Flèches | choisir le morceau (gauche, droite) et le niveau (haut, bas) |
| Entrée | jouer |
| D | démonstration : le jeu joue tout seul |
| R | réglages dans le menu, recommencer pendant une partie |
| Haut, bas | vitesse de défilement pendant une partie |
| Échap | quitter |
| F11 | plein écran |

Pour ajouter un morceau, dépose un fichier `.mid` sur la fenêtre. Le jeu en tire jusqu'à cinq niveaux simplifiés, de « Débutant » à « Expert », et garde l'original sous le nom « Complet ».

## Score

Le score va jusqu'à 1 000 000 : 90 % pour la précision, 10 % pour le combo.

| Jugement | Écart maximal | Points |
|---|---|---|
| Exact | 18 ms | 100 % |
| Parfait | 36 ms | 95 % |
| Bien | 70 ms | 70 % |
| Moyen | 120 ms | 30 % |
| Raté | au-delà | 0 % |

- Les notes de plus de 350 ms doivent être tenues ; tu peux relâcher un peu avant la fin.
- Une fausse note retire des points et casse le combo.
- La vélocité et la pédale ne comptent pas.

## Données

Réglages, scores, parties, morceaux importés et mesures sont dans `%APPDATA%\rythm-game`.

## Développer

```
cargo test --workspace
cargo run --release -p rythm-game
```

[Architecture et décisions](docs/architecture.md) · [Journal des mesures](docs/mesures.md)

Police : [Barlow](https://github.com/jpt/barlow), licence OFL.
