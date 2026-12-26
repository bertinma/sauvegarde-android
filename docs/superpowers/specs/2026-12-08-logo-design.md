# Logo de Sauvegarde Android — conception courte

## Intention

L'app porte encore l'icône par défaut de Tauri (deux anneaux bleu et jaune). Il lui faut un logo à elle, **moderne, simple, qui montre la sauvegarde** (demande de l'utilisateur), pour que des proches non-techniciens la reconnaissent dans le Dock, le Finder, le menu Démarrer et l'installateur.

## Pistes envisagées

| Piste | Pour | Contre |
|---|---|---|
| 1. Le téléphone rangé dans une boîte | La plus parlante, la moins banale | Plus « illustration » que « moderne » |
| 2. Une flèche qui sort du téléphone vers un bac | Symbole connu de « copier vers » | Ressemble à n'importe quelle app de téléchargement |
| **3. Le téléphone et sa copie cochée** ✅ *choisie par l'utilisateur* | La plus moderne, dit « c'est fait » | Deux téléphones se confondent à 16 px |

J'avais recommandé la 1 ; l'utilisateur a choisi la 3.

## Le dessin (piste 3)

- Un carré aux coins très arrondis, fond **vert sauge `#e8ede4`**.
- Derrière, le téléphone d'origine : **blanc papier `#fafbf7`**. Devant, décalée en bas à droite, sa copie : **jaune tournesol `#f4c430`**, avec une **coche**. Contours et coche en **vert très foncé `#1e2a22`**, traits épais.
- Les couleurs sont celles de l'app (choix de Claude, à corriger si besoin).
- **Petites tailles :** le même dessin est d'abord essayé à 16 et 32 px. S'il n'y est pas net, ces tailles utilisent la variante simplifiée (la copie jaune cochée seule, même fond).

## Où il apparaît

- L'icône de l'app sur Mac et Windows : Dock, Finder, `.dmg`, menu Démarrer, barre des tâches, installateur (`src-tauri/icons/`).
- En haut du README.
- Le dessin source (SVG) est gardé dans le dépôt, sous `docs/logo/`.

## Contraintes

- **Forme Mac :** depuis macOS 26, une icône qui ne suit pas la forme arrondie standard est affichée dans un carré gris. Le dessin suit la grille d'Apple (carré arrondi de 824 px sur une toile de 1024 px).
- **Lisible à 16 px** (voir « Petites tailles »).
- Le nouveau logo arrive chez les proches avec la prochaine version (0.1.2), par la mise à jour automatique. Le tag et la publication de la 0.1.2 se feront avec l'accord de l'utilisateur.

## Anti-objectifs

- Une icône qui ferait passer l'app pour un produit Google : ni robot Android ni vert de Google.
- Une icône illisible ou confuse en petit.
- Un logo générique, interchangeable avec n'importe quelle app de copie.

## Laissé au constructeur

- Les proportions exactes, l'épaisseur des traits et le décalage entre les deux téléphones, tant que le dessin reste celui ci-dessus.
- L'outil : SVG écrit à la main, puis `tauri icon` pour produire toutes les tailles. Si la variante des petites tailles est utilisée, les fichiers `.icns` et `.ico` sont assemblés pour l'inclure.
- La vérification : construire l'app et regarder l'icône en 16, 32, 128 et 512 px, sur ce Mac.

## Ce que les essais ont tranché

- **Petites tailles :** le dessin complet reste net à partir de 24 px. Seule la taille 16 px utilise la variante simplifiée.
- **Forme Mac :** sur macOS 27, la marge de la grille d'Apple provoque le carré gris à 16 et 32 px. Le `.icns` a donc la marge à partir de 64 px, et pas en dessous.
- **Refaire les icônes :** `scripts/icones.sh`, à partir de `docs/logo/logo.svg` et `docs/logo/logo-petit.svg`.
