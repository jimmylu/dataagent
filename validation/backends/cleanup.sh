#!/usr/bin/env bash
set -u
for name in mv-validation-presto mv-validation-druid mv-validation-zk mv-validation-doris; do
 if docker container inspect "$name" >/dev/null 2>&1; then docker rm -f "$name"; fi
done
if docker network inspect mv-validation >/dev/null 2>&1; then docker network rm mv-validation; fi
# Cached images are deliberately retained; no global Docker prune is performed.
