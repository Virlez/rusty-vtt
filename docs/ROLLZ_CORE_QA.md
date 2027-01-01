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
