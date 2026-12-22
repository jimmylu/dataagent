#!/bin/sh
# 目标主机采样：输出单行 JSON，供 workload.py --audit-cmd 使用（审计行数、目录库大小、磁盘余量）。
# 只读，不持有口令：数据库口令由 ~/.pgpass、PGPASSFILE 或密钥管理工具注入的环境变量提供。
# 用法：
#   METRIC_ACCEPT_DATABASES=metric_meta \
#   METRIC_ACCEPT_DISK_PATHS=/var/lib/postgresql:/var/lib/doris:/backup \
#   python3 scripts/acceptance/workload.py ... --audit-cmd 'sh scripts/acceptance/sample_host.sh'
# 未设置 METRIC_ACCEPT_DATABASES 时不连接数据库，只输出磁盘余量。
set -u
psql_bin=${METRIC_ACCEPT_PSQL:-psql}
host=${METRIC_ACCEPT_PGHOST:-127.0.0.1}
port=${METRIC_ACCEPT_PGPORT:-5432}
user=${METRIC_ACCEPT_PGUSER:-postgres}
databases=${METRIC_ACCEPT_DATABASES:-}
paths=${METRIC_ACCEPT_DISK_PATHS:-}
first=1

emit() {
    if [ "$first" -eq 1 ]; then first=0; else printf ','; fi
    printf '"%s":%s' "$1" "${2:-null}"
}

query() {
    "$psql_bin" -XqAt -h "$host" -p "$port" -U "$user" -d "$1" -c "$2" 2>/dev/null
}

printf '{'
if [ -n "$databases" ] && command -v "$psql_bin" >/dev/null 2>&1; then
    for table in events completions admissions; do
        total=0
        known=1
        for database in $(printf '%s' "$databases" | tr ',' ' '); do
            value=$(query "$database" "SELECT count(*) FROM metric.$table")
            case "$value" in
                ''|*[!0-9]*) known=0 ;;
                *) total=$((total + value)) ;;
            esac
        done
        if [ "$known" -eq 1 ]; then emit "audit_$table" "$total"; else emit "audit_$table" ''; fi
    done
    total=0
    known=1
    for database in $(printf '%s' "$databases" | tr ',' ' '); do
        value=$(query "$database" 'SELECT pg_database_size(current_database())')
        case "$value" in
            ''|*[!0-9]*) known=0 ;;
            *) total=$((total + value)) ;;
        esac
    done
    if [ "$known" -eq 1 ]; then emit pg_database_bytes "$total"; else emit pg_database_bytes ''; fi
fi
if [ -n "$paths" ]; then
    for path in $(printf '%s' "$paths" | tr ':' ' '); do
        value=$(df -k "$path" 2>/dev/null | awk 'NR==2 {print $4}')
        case "$value" in
            ''|*[!0-9]*) emit "disk_free_kib_$path" '' ;;
            *) emit "disk_free_kib_$path" "$value" ;;
        esac
    done
fi
printf '}\n'
