# Journal des mesures

Le jeu ajoute une ligne à `%APPDATA%\rythm-game\mesures.jsonl` après chaque partie. On note ici les séances utiles, pour comparer les versions.

- **De la frappe à l'image** : de l'arrivée de la frappe dans le jeu à l'envoi de l'image. N'inclut ni le trajet USB ni le retard de l'écran.
- **Sortie du son** : de l'écriture d'un son à sa sortie de la carte, selon Windows.
- **Erreur de mesure** : écart entre l'heure réelle des frappes du piano simulé et celle que le jeu a jugée.

| Date | Version | Machine | Images/s | Frappe à image (médiane, 99 %) | Sortie du son | Erreur de mesure (moyenne, écart-type) |
|---|---|---|---|---|---|---|
| 2026-12-29 | 0.1.0 | GitHub, sans carte graphique, son partagé | 72 puis 6 | 3,8 ms, 15,7 ms puis 119 ms, 684 ms | 14,9 ms | 0,00 ms, 0,07 ms |
| 2026-12-29 | 0.1.0 | GitHub, sans carte graphique, son exclusif | 84 puis 5 | 4,2 ms, 13,5 ms puis 126 ms, 683 ms | 4,8 ms | −0,03 ms, 0,37 ms |

Le même commit (`257a6c9`) a donné 2712 images, puis 154 une fois relancé : ces machines dessinent sans carte graphique, à une vitesse très variable. Le jeu lui-même prend environ 0,6 ms par image, le reste est l'attente de l'affichage. Leurs images par seconde ne disent donc rien d'un vrai PC ; l'erreur de mesure, elle, est restée sous 0,5 ms même à 5 images par seconde.
