#!/usr/bin/env bash
set -euo pipefail
# Only mv-validation-* containers belong to this experiment. Run cleanup.sh afterwards.
mode=${1:-all}
if [[ "$mode" == all || "$mode" == doris ]]; then
 docker run -d --name mv-validation-doris -p 127.0.0.1:19030:9030 -p 127.0.0.1:18030:8030 apache/doris:all-in-one-4.1.3
fi
if [[ "$mode" == all || "$mode" == druid ]]; then
 docker network inspect mv-validation >/dev/null 2>&1 || docker network create mv-validation
 docker run -d --name mv-validation-zk --network mv-validation --entrypoint java apache/druid:26.0.0 -cp '/opt/druid/lib/*' org.apache.zookeeper.server.ZooKeeperServerMain 2181 /tmp/zk
 docker run -d --name mv-validation-druid --network mv-validation -p 127.0.0.1:18082:8082 -e druid_zk_service_host=mv-validation-zk:2181 -e druid_generic_useDefaultValueForNull="${DRUID_LEGACY_NULL:-false}" -e druid_processing_numThreads=1 -e druid_processing_numMergeBuffers=2 -e druid_processing_buffer_sizeBytes=10000000 -e DRUID_XMX=512m -e DRUID_XMS=512m -e DRUID_MAXDIRECTMEMORYSIZE=256m apache/druid:26.0.0 broker
fi
if [[ "$mode" == all || "$mode" == presto ]]; then
 docker run -d --name mv-validation-presto -p 127.0.0.1:18080:8080 prestodb/presto:0.295
fi
# Once services are ready: python3 -I /absolute/path/to/validation/backends/run.py ENGINE
