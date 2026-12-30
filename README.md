# Rythm Game

Jeu de rythme pour Windows qui se joue avec un vrai piano MIDI/USB. Les notes tombent vers le clavier, tu joues les vraies touches, et ton timing fait ton score.

![Une partie sur 88 touches](docs/capture.png)

## Jouer

1. Ouvre la [dernière vérification réussie](https://github.com/timotheemillot/rythm-game/actions/workflows/windows.yml?query=is%3Asuccess), télécharge `rythm-game-windows` en bas de la page, décompresse et lance `rythm-game.exe`. Il n'y a rien à installer.
2. Branche ton piano en USB et allume-le. Son nom apparaît en haut à droite, même si tu le branches après avoir lancé le jeu.
3. Commence par **Test de précision** : à la fin, le jeu propose un bouton pour corriger ton décalage.

Windows peut afficher un avertissement, car le programme n'est pas signé : « Informations complémentaires », puis « Exécuter quand même ».

Tout se fait à la souris. Pendant une partie, Échap ou le bouton « Pause » (bouge la souris) ouvre le menu de pause : reprendre après un décompte de 3 secondes, recommencer ou quitter ; la molette change la vitesse de défilement. Au clavier, Entrée valide, Échap revient en arrière (ou met en pause) et F11 passe en plein écran.

Deux affichages, au choix à côté de « Jouer » : **Vertical**, où les notes tombent sur le clavier, et **Partition**, où elles défilent sur des portées jusqu'à la ligne rouge. Le jeu et les scores sont les mêmes. En partition, la traînée de couleur montre la durée à tenir (jaune à la main droite, bleu à la main gauche).

Morceaux fournis, de cinq niveaux chacun : **Laque noire** (de cinq touches au clavier entier), **Petite mécanique** (rapide, dans une seule octave) et **Grand large** (valse lente, sur presque tout le clavier). Le **Test de précision** sert à régler ton décalage.

Pour ajouter un morceau, clique sur « Ajouter un fichier MIDI » ou dépose un fichier `.mid` sur la fenêtre. Le jeu en tire jusqu'à cinq niveaux simplifiés, de « Débutant » à « Expert », et garde l'original sous le nom « Complet ».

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
- Une fausse note est signalée et comptée dans les résultats, mais ne coûte ni points ni combo.
- La vélocité et la pédale ne comptent pas.

## Données

Réglages, scores, parties, morceaux importés et mesures sont dans `%APPDATA%\rythm-game`.

## Développer

```
cargo test --workspace
cargo run --release -p rythm-game
```

[Architecture et décisions](docs/architecture.md) · [Journal des mesures](docs/mesures.md)

Polices : [Barlow](https://github.com/jpt/barlow) et, pour les signes musicaux, un extrait renommé de [Bravura](https://github.com/steinbergmedia/bravura) (`tools/police_musicale.py`). Licence OFL.
