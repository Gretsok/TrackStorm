# Mesures

Un projet de **5 000 tâches et 100 000 événements**, écrit en passant par les vraies règles : c'est
environ un an de travail pour dix agents qui racontent chacun une trentaine d'étapes par jour. Relevé le
29 décembre 2026, en version optimisée, sur un PC portable (Core i9-12900H, 16 Go) sous Windows 11.

## La base et le serveur des IA

| Geste | Médiane | Pire de vingt |
|---|---|---|
| Ouvrir le projet | 38 ms | 61 ms |
| Relire quand rien n'a changé (chaque seconde) | 0,01 ms | 0,08 ms |
| Écrire une note | 0,3 ms | 0,7 ms |
| Un autre écrit, puis on relit | 32 ms | 33 ms |
| Lire le journal d'une tâche | 0,05 ms | 0,2 ms |
| Lire tout le journal | 130 ms | 134 ms |

Une IA attend moins de 6 ms la réponse de chaque outil, et 50 ms au démarrage du serveur. Le fichier pèse
48 Mo.

L'état entier est relu quand un autre a écrit : 32 ms ici, dans un fil à part, donc sans effet sur la
fenêtre. C'est ce qui grandirait le premier avec le nombre de tâches ; la longueur du journal ne compte
pas.

## La fenêtre

Temps de calcul d'une image, à 1 600 × 1 000. Un écran à 60 images par seconde laisse 16,7 ms.

| Geste | Médiane | Pire image |
|---|---|---|
| Tableau qui défile | 0,8 ms | 2,2 ms |
| Kanban | 0,5 ms | 0,8 ms ; 13 ms à l'ouverture |
| Activité qui défile | 0,4 ms | 0,5 ms ; 11 ms à l'ouverture |
| Recherche, par lettre tapée | 12 ms | 14 ms |
| Ouvrir une fiche dont la timeline compte 9 000 lignes | 1,1 ms | 6,8 ms |
| Arrivée d'une nouvelle | 3,3 ms | 9,3 ms |

Le temps de la carte graphique n'y est pas compté.

## Refaire

```
cargo run --release -p trackstorm-store --example big_project -- gros.trackstorm
cargo test --release -p trackstorm-app --test performance -- --ignored --nocapture
```

Non mesuré : une base PostgreSQL lointaine, où chaque échange paie le trajet jusqu'au serveur.
