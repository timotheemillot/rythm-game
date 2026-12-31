# Architecture

## Principe

Le score ne dépend que de l'heure des frappes, jamais de l'affichage.

```
piano ─ pilote ─> midi_in (date la frappe) ─┬─> jeu : jugement, puis affichage
                                            └─> audio : son du piano, si activé
carte son ─> audio (relevés d'horloge) ─────> SyncClock : heure → position du morceau
```

- **`crates/core`** : règles du jeu, sans entrée/sortie. Format des morceaux, import MIDI, jugement, score, replays, synchronisation des horloges.
- **`crates/app`** : programme Windows. Entrée MIDI, son, affichage, menus, fichiers.

## Fils d'exécution

| Fil | Rôle |
|---|---|
| pilote MIDI | date la frappe et la dépose dans des files sans verrou |
| audio | remplit la carte son et publie des relevés d'horloge |
| principal | attend l'écran, lit les frappes et l'heure, juge, dessine |
| surveillance MIDI | détecte les branchements |

## Décisions

1. **Rust natif, sans moteur de jeu.** Aucune pause de ramasse-miettes, contrôle complet de l'ordre des opérations.
2. **La carte son est l'horloge de référence.** Elle dérive par rapport à l'ordinateur ; `SyncClock` suit cette dérive en lissant le bruit.
3. **WASAPI partagé par défaut, exclusif quand le jeu produit le son du piano.** Avec un clavier qui a ses propres sons, seule la synchronisation de l'accompagnement compte, et l'horloge s'en charge. Le mode exclusif couperait le son des autres logiciels sans rien apporter. ASIO reste possible plus tard, comme autre sortie dans `audio/`.
4. **WinMM pour le MIDI.** Compatible avec tous les claviers et toutes les versions de Windows. Son horodatage est à la milliseconde ; on date donc nous-mêmes avec `QueryPerformanceCounter`, l'horloge que WASAPI utilise aussi.
5. **L'écran d'abord, les frappes ensuite.** À chaque image, on attend l'écran avant de lire les frappes et l'heure, pour afficher l'état le plus récent.
6. **Un seul envoi à la carte graphique par image.** Tout est un rectangle arrondi ou un glyphe.
7. **Positions en ticks dans les fichiers**, temps réel calculé au chargement. Nécessaire pour la partition et l'éditeur.
8. **Un score est lié à l'empreinte du niveau et à la version des règles** (`replay::RULES`). Changer le jugement impose d'augmenter `RULES`. Au démarrage, les scores des règles précédentes sont recalculés à partir des parties enregistrées.

9. **La souris d'abord.** Chaque action a un bouton (`ui::Action`). Au clavier, seulement Entrée pour valider, Échap pour revenir, et les flèches ; pas d'aide-mémoire de touches à l'écran.
10. **Les fausses notes ne coûtent rien** (demande de Tim, règles 2) : signalées par un halo rouge, sans libellé ni décompte à l'écran (le total reste dans les données), sans effet sur les points, le combo ou la vie. Conséquence connue : marteler toutes les touches rapporte des points. À revoir avant un classement en ligne.
11. **La pause recule le morceau de 3 s.** Pendant le décompte, les notes défilent à nouveau jusqu'au point d'arrêt : on reprend en rythme. Les notes déjà jugées le restent et une tenue en cours est acquise. La pause est enregistrée dans la partie (`replay::PAUSE`), le score reste donc recalculable.
12. **La partition est un second dessin du même état** (`play/partition.rs`). `notation::Score` écrit le niveau une fois au lancement (figures, altérations, silences, ligatures) ; chaque tête garde l'heure exacte de sa note, seule la figure est arrondie. L'espacement suit le temps réel : la vitesse est constante et viser la ligne rouge est aussi juste qu'en vertical.
13. **Partition simplifiée volontairement** : une voix par portée (la traînée montre la vraie durée quand des notes se chevauchent), ligatures horizontales, une seule armure par morceau. Les notes extrêmes sont écrites à l'octave (8va, 15ma).
14. **La difficulté et l'étendue sont indépendantes** (demande de Tim). « Petite mécanique » : rapide, dans une octave à tous les niveaux. « Grand large » : lent, sur près de quatre octaves dès le niveau Débutant. Tout nouveau morceau garde l'échelle de vitesse de « Laque noire » (0,7 à 3 notes/s), vérifiée par les tests de `compose.rs`.

## Prévu

- **Éditeur** : le format JSON se lit et s'écrit sans perte, et `Song::validate` refuse un morceau incohérent.
- **Pédale** : déjà enregistrée dans les parties ; `Chart::pedal` attend la piste.

## Vérification automatique

À chaque envoi sur `main`, GitHub teste les règles, compile sous Windows, puis lance le vrai programme avec un piano simulé (`tools/partie_automatique.py`). Une étiquette `v…` publie la version.
