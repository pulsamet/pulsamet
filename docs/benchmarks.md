# Benchmarks

Aucune mesure n'a encore été réalisée. Ce document fixe l'objectif et la méthode, et contient un tableau de résultats à remplir. Aucun chiffre de performance ne doit être cité tant que ce tableau est vide.

## Objectif de la spécification

Absorber 100 événements par seconde de façon soutenue pendant 15 minutes sur une petite machine virtuelle, sans perte d'événement et sans que le tampon `event_buffer` ne grossisse indéfiniment.

## Méthodologie proposée

1. Machine : une petite VM dédiée (noter vCPU, mémoire, type de disque, hébergeur), avec la configuration `compose.yaml` par défaut, une version d'image fixée et le générateur de charge sur une autre machine.
2. Données : un site de test, plusieurs domaines et chemins, une part d'événements personnalisés avec propriétés, des user-agents et IP variés pour obtenir de nombreuses clés visiteur. Le point de collecte limite chaque IP à 600 requêtes par minute : répartissez la charge sur plusieurs IP source (ou transmettez des `X-Forwarded-For` distincts depuis un proxy de confiance) afin de ne pas mesurer la limite de débit.
3. Charge : 100 requêtes par seconde vers `POST /api/v1/collect` pendant 15 minutes, corps JSON `text/plain` conformes au format du tracker, précédées d'un échauffement de quelques minutes.
4. Mesures côté client : taux de réponses `202`, latence (médiane, p95, p99), erreurs.
5. Mesures côté serveur : charge CPU et mémoire par conteneur, nombre de lignes de `event_buffer` non transférées (`flushed_at IS NULL`) au cours du temps, délai entre la réception et l'apparition dans ClickHouse, taille des tables.
6. Vérification d'intégrité : le nombre d'événements dans ClickHouse (avec `FINAL`) doit égaler le nombre d'événements acceptés envoyés, hors événements volontairement ignorés.
7. Scénario de panne : arrêter ClickHouse pendant la charge, le redémarrer, mesurer le temps de rattrapage et vérifier l'absence de perte et de doublon.
8. Répéter au moins trois fois et conserver les valeurs brutes.

## Résultats

| Date | Version | Machine | Débit soutenu | Durée | Réponses 202 | Latence p95 | Latence p99 | CPU max | Mémoire max | Retard max du tampon | Événements perdus | Remarques |
|---|---|---|---|---|---|---|---|---|---|---|---|---|
| | | | | | | | | | | | | |
