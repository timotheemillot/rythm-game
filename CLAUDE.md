# Consignes

- Tim ne valide pas de pull requests : petits commits directement sur `main`, vérification Windows au vert avant de publier une version.
- Textes du jeu, commentaires et documentation en français ; noms dans le code en anglais.
- `crates/core` reste sans entrée/sortie. Tout changement de jugement ou de score a un test dans `crates/core/tests/scoring.rs` et augmente `replay::RULES`.
- Dans le fil audio et la réception MIDI : pas d'allocation, pas de verrou, pas de fichier.
- Pendant une partie : pas d'écriture sur le disque depuis le fil principal.
- Une décision d'architecture se note dans `docs/architecture.md`, une séance de mesure dans `docs/mesures.md`.
