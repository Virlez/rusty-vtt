# Recette exploratoire — Rollz Core

**Date :** 1er janvier 2027. **Base :** `ee5d81cbf73e713a06199dcafead8ee34f8f4696`. **Moteur :** Rollz Core v0.1.0, `b08e51b713414e58c285ce266ce2f3eaf65dd008`.

## Charte

Mission : explorer le remplacement du moteur de dés en privilégiant la non-régression des joueurs et du MJ. Risques : calculs, affichage des réussites, confidentialité, persistance des résultats, raccourcis et règles 5e. Timebox ciblée de 25 min (arrêt anticipé après couverture initiale, investigation et retests des anomalies). Serveur Rust local sur port éphémère, monde fictif et trois contextes Chromium indépendants, MJ/Alice/Bob, 1366×900. Aucun compte réel, aucune campagne réelle et aucun fournisseur distant. Captures et traces locales au besoin ; détail des résultats et droits contrôlés aussi sur les snapshots HTTP.

## Notes de session (Chromium 151.0.7922.34)

| Étape | Observation |
| --- | --- |
| Connexion des trois contextes | Sessions distinctes, monde de démonstration isolé. |
| Barre de dés, d20 | Même identifiant, résultat et détail reçu par MJ/Alice/Bob, valeur 1–20. |
| `/r 5d6>=1`, `/r 2d6r6>=7` | 5 puis 0 réussites, affichage et détail des relances cohérents dans les trois vues. |
| `/r 10+5-3` | 12, aucun `randomSource` inventé. |
| Tour des profils | Aveugle au MJ seul, personnel à l'auteur seul, MJ à l'auteur/MJ, murmure aux deux joueurs autorisés ; DOM et snapshots conformes. |
| Tour des erreurs | 101 dés cumulés, opérateur manquant, modificateur > 1M, d1, répétition non supportée refusés ; historique partagé strictement inchangé. |
| Raccourci | **Bug reproduit** : 5d6>=1 fonctionne dans le chat mais le formulaire du raccourci le refuse. |
| Retest | Après correction, 5d6R1>=1 sauvegardé, rechargé puis lancé depuis la barre ; 5 réussites reçues. |
| Interruption | Rechargement puis extinction/redémarrage du serveur : résultats et identifiants strictement identiques, aucun nouveau tirage. |
| Console | Aucune exception JavaScript pendant le tour multi-session. |
| Investigation initiative | L'enregistrement par l'API du modificateur +100 stocke un nombre JSON flottant (100.0). `as_i64` le remplaçait silencieusement par zéro : le test a observé 6 au lieu de 101–120. Reproduction unitaire rouge, correction et vert ; cas ajouté à l'E2E de rencontre. |

## Non-régression

- Deux tests Rust supplémentaires pour le contrat de jet (seuils, relance, calculs sans dés, opérateurs, bornes). Le seuil était rouge avant intégration (HTTP 400 dans l'ancien parseur), vert après.
- Test Rust de l'initiative sauvegardée : rouge (6) puis vert (101–120).
- Deux nouveaux scénarios E2E (résultats partagés et secrets, raccourci avancé). Le test de raccourci était rouge (dialogue reste ouvert), puis vert après correction du filtre lexical. Le scénario de rencontre vérifie désormais également le modificateur sauvegardé.
- Suite Rust : 44/44 ; Clippy toutes cibles avec `-D warnings` vert ; 13/13 E2E Chromium sur la version finale. Sept suites d'intégration HTTP vertes couvrant notamment dés verrouillés et repos du module 5e, SSE, authentification, droits, persistance. Le test de propriété des modificateurs et le quota de dés restent actifs.
- Le build n'active pas RANDOM.ORG : les jets de jeu utilisent `rollz_core::crypto_draw`, l'aléa cryptographique du système, sans appel externe. Les identifiants techniques conservent leur générateur préexistant.

## Couverture et limites

Couvert : commandes, dés rapides, macros, résultats multiples par table mais un seul résultat par message, confidentialité des cinq modes, relances et seuils, reconnexion, redémarrage, limites et régression 5e. Les anciennes sauvegardes sans `totalKind` restent affichées comme avant. Les formules à répétitions ou séparées par `;` ne sont pas proposées ; pas de nouvelle interface d'avantage/désavantage. Pas de test sur une campagne réelle, OS Windows ni navigateur Safari physique. Les tests Firefox et WebKit sont pris en charge par la CI GitHub existante, séparée de la session Chromium locale.

Les deux anomalies détectées ont été transformées en tests automatisés ciblés. Aucun changement de scénario, de permissions ni de publication de binaire. Les termes GPL-3.0 du programme lié sont explicités dans les notices et restent à valider avant redistribution.

# Campagne complémentaire : formules et limites

**Base :** `25d122c17f7e6fc7f7d9c2d7646e82c4dc4ecd74` (PR #10). **Charte :** rompre les hypothèses du consommateur Rusty VTT à la frontière formule → parsing → tirage → détail → chat/macro. Les contrôles déterministes de présentation ne remplacent pas les jets réels. Timebox : 25 min, arrêt après couverture ciblée et retests ; monde de démonstration isolé. Chromium 151 et Firefox 151, trois contextes indépendants ; aucun service externe.

## Oracles indépendants (Rust)

Le parseur, l'évaluateur Rollz et le formateur de Rusty sont réellement exécutés. Seule la source d'entropie est injectée via une bande de valeurs fixes ; chaque appel doit respecter le nombre de dés et les faces, aucune demande supplémentaire n'est tolérée. Cas clés :

| Formule | Valeurs fixes / oracle attendu |
| --- | --- |
| `2d6+1d8-3` | `[2,5]`, `[8]` ⇒ 12 |
| `-2d6+1d6-4` | pool d6 `[1,6,4]` ⇒ −7 ; ordre et signes conservés |
| `5d6>=4` | `[1,3,4,5,6]` ⇒ 3 réussites, égalité comprise |
| `d6>=4` / `3d6>=7` | 4 ⇒ 1 réussite ; seuil impossible ⇒ 0 |
| `3d6R2>=4` | originaux `[1,2,6]`, relances `[2,4]` ⇒ finaux `[2,4,6]`, 2 réussites ; le 2 relancé n'est pas relancé encore |
| `2d6R1` | `[1,1]` puis `[1,6]` ⇒ 7, exactement deux demandes |
| `3d6R2` | `[3,4,6]` ⇒ 13, aucune demande de relance |
| `2d6>=4+1d8-3` | `[3,4]`, `[8]` ⇒ total 6 (pas « 6 réussites ») |
| `-2d6>=4+3` | `[4,6]` ⇒ une réussite nette signée |
| `100d100000+1000000` / `-100d100000-1000000` | tous les dés à 100 000 ⇒ +11 000 000 / −11 000 000 |
| `100d6R6>=4` | 100 originaux puis 100 relances ; 100 réussites, exactement 200 valeurs demandées |
| 80 caractères `+1` × 40 | 40, aucune entropie consommée |

44 entrées refusées et vérifiées **avant tout appel à l'entropie** : agrégat > 100 dés y compris négatifs, faces 0/1/100 001 et overflow u32, nombre de dés 0 et overflow i32/u32, modificateurs au-delà de ±1M et overflow i64, 81 caractères, relances 0/hors faces/doublées, seuil nul/doublé/overflow, opérateurs manquants ou doublés, comparateurs non supportés, parenthèses, syntaxe de répétitions/multi-formules non proposée, caractères Unicode non reconnus, NUL, vide. Les seuils > nombre de faces sont valides et donnent zéro réussite ; ils ne sont pas confondus avec un seuil interdit de zéro. Les cas limites autorisés et refusés sont des partitions explicites.

Fournisseur : réponses vides, trop courtes, trop longues, avec zéro/hors faces, et erreur d'entropie donnent une erreur contrôlée 500. Un calcul constant n'a pas de faux `randomSource`; un jet réel est étiqueté `crypto`. Test génératif supplémentaire : formule mixte signée, valeurs d6/d8 et modificateur générés, résultat recalculé indépendamment (`nombre de succès - d8 + modificateur`).

**Mutations ciblées** (modifications temporaires de l'adaptateur restaurées avant vérification finale) : quota 101, min faces 1, max faces 100001, modificateur 1000001, longueur 81, opérateur absent accepté, succès affichés comme une somme, signe du détail perdu, originaux remplacés par les finaux. **9/9 détectées**, pas un score global de mutation du dépôt.

## Anomalies reproduites et corrigées

1. Commande `/blindroll` vide (ou multiligne) tombait dans le parcours chat public : trace réelle `kind:chat, mode:public`. Les alias de jet restent des jets même incomplets ; refus sans mutation, légitime multiligne normalisée et filtrée correctement. Régression E2E rouge puis verte.
2. Une macro `0d6`, `d6R7` ou autre formule invalide pouvait remplacer une macro valide (filtre lexical). Validation côté serveur par le même parseur avant enregistrement local. Nouvelle route authentifiée, limite JSON 4 Kio, budget partagé 120 actions/minute, zéro tirage, zéro persistance/révision et aucune donnée de jeu retournée. E2E : 401, 400, 413, 429, cas valides et session MJ indépendante ; ancien raccourci reste utilisable après reload. Régression rouge puis verte.
3. Les espaces/tabulations/sauts de ligne étaient retirés par Rollz mais pas tous par le résultat Rusty : normalisation unique, test unitaire rouge puis vert.
4. À 1 024 × 768, une formule valide de 80 caractères produisait un élément de 642 px dans 268 px (panneau 657 px pour 298 px). Retour à la ligne du détail et de la formule ; mesure après correction 298/298 dans les deux navigateurs. Régression E2E rouge puis verte.

## Recette réelle après correction

Dans **Chromium et Firefox**, douze formules positives / négatives / mixtes et aux limites jouées avec de vrais dés. Comparaison exacte de l'identifiant, du résultat et des détails dans les trois snapshots ; calcul dé par dé à partir des valeurs affichées (pas du moteur). Exemples Chromium : `8d6>=4` 2 réussites, `4d6R2>=5` 3 réussites, `2D6 + 1d8 - 3` total 11, `-100d100000-1000000` total -6 040 548 ; Firefox : `8d6>=4` 4 réussites, `4d6R2>=5` 1 réussite, `-100d100000-1000000` total -6 095 766. Ces valeurs sont des observations, pas des oracles constants. 16 entrées invalides par navigateur : historique des autres joueurs intact, saisie préservée. Tour de confidentialité (commandes vides/multilignes), validation des macros, rechargement, viewport 1024×768 ; aucun débordement ni exception JS de la page après correction.

En plus des 44 tests Rust précédents : 9 tests Rust (dont la matrice des 44 refus et le test génératif), 5 nouveaux E2E par navigateur. 53 tests Rust, Clippy strict et 7 suites HTTP ; 18/18 E2E Chromium local (suite entière), 5/5 nouveaux E2E Firefox local. La CI existante exécute la suite entière Chromium, Firefox et WebKit. Pas de test statistique visant à « prouver » l'aléa cryptographique ; ce contrôle n'est pas pertinent pour cette frontière. Pas de test de charge sur une instance publique, ni de changement de syntaxe des répétitions ou de mode de jeu.
