# Intégration de Rollz Core

Remplacer le parseur et le calcul des jets du serveur par le crate natif Rollz Core v0.1.0, épinglé à son commit. La table reste indépendante, sans WASM ni appel réseau pour les dés. Le serveur seul décide des résultats et conserve les permissions, le format historique des messages et les limites existantes. Les jets de seuil et les relances simples deviennent disponibles dans les commandes actuelles et les macros ; pas de nouvelle interface ni de résultats multiples dans un message. L’initiative et les dés du module 5e utilisent le même générateur cryptographique, les règles de jeu restent dans Rusty VTT. Les secrets de session ne sont pas des dés et restent inchangés.

Approches : conserver le moteur local dupliqué (écart croissant), appeler un service distant (dépendance et latence inutiles), ou lier le crate natif (retenu). Le calcul reste synchrone dans la transaction car le fournisseur local est immédiatement disponible ; aucun I/O réseau sous le verrou. Les calculs numériques sans dés restent compatibles.

Les notices MIT des sources existantes restent intactes ; la combinaison liée avec Rollz Core est soumise à GPL-3.0 lors de sa redistribution. Le changement est proposé en PR, sans merge ni publication de binaire.
