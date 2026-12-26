#!/bin/sh
# 脱离 agent 运行长稳负载：start 后台启动，status 查看进度，stop 优雅停止，report 汇总结果。
# 用法：
#   soak.sh start  --dir DIR --spec SPEC --qps 5 --seconds 86400 [--hourly-burst 30@60]
#                  [--concurrency 32] [--window 300] [--service-pid PID] [--audit-cmd CMD]
#                  [--max-error-rate 0.001] [--targets targets.json] [--enforce-targets]
#   soak.sh status --dir DIR
#   soak.sh stop   --dir DIR
#   soak.sh report --dir DIR
# 启动用 nohup；目标主机上可改为：
#   systemd-run --unit=metric-soak --property=WorkingDirectory="$PWD" \
#     /usr/bin/python3 scripts/acceptance/workload.py --spec ... --output DIR/run.jsonl
# systemd-run 下没有 pid 文件，用 systemctl stop metric-soak 停止，journalctl -u metric-soak 取日志。
set -eu
here=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
command=${1:-}
[ -n "$command" ] || { echo '需要 start、status、stop 或 report' >&2; exit 2; }
shift
dir=
while [ $# -gt 0 ]; do
  case $1 in
    --dir) dir=$2; shift 2 ;;
    *) break ;;
  esac
done
[ -n "$dir" ] || { echo '需要 --dir DIR' >&2; exit 2; }
run=$dir/run.jsonl
pidfile=$dir/pid

case $command in
  start)
    [ ! -e "$pidfile" ] || { echo "已在运行或残留 pid 文件：$pidfile" >&2; exit 1; }
    [ ! -e "$dir/stop" ] || { echo "残留停止文件：$dir/stop" >&2; exit 1; }
    mkdir -p "$dir"
    # shellcheck disable=SC2086
    nohup python3 "$here/workload.py" "$@" --output "$run" --stop-file "$dir/stop" \
      >>"$dir/run.log" 2>&1 &
    echo $! >"$pidfile"
    echo "started pid $(cat "$pidfile") log $dir/run.log"
    ;;
  status)
    if [ -f "$pidfile" ] && kill -0 "$(cat "$pidfile")" 2>/dev/null; then
      echo "running pid $(cat "$pidfile")"
    else
      echo 'not running'
    fi
    [ -f "$run" ] && tail -n 1 "$run" || echo '尚无输出'
    ;;
  stop)
    : >"$dir/stop"
    echo "已写入 $dir/stop；当前窗口结束后退出，结果标记为 partial"
    ;;
  report)
    [ -f "$run" ] || { echo '尚无结果' >&2; exit 1; }
    grep -E '"kind": ?"(start|total|growth|rss_growth|verdict)"' "$run" || cat "$run"
    ;;
  *)
    echo "未知命令：$command" >&2
    exit 2
    ;;
esac
