#!/usr/bin/env bash
#
# 多平台 release 打包：linux / darwin / windows × amd64 / arm64，共 6 个目标。
#
# 产物输出到仓库根 dist/（已 gitignore），每个包内固定包含：
#   server / server.exe、job / job.exe、config.toml.example、README.txt
#
# 用法：
#   ./scripts/package.sh [target...]   # 不传参数表示全部 6 个目标
#   just dist
#
# 缺工具链时只跳过相关目标并提示安装命令，不影响其它目标。
set -euo pipefail

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$REPO_ROOT"

DIST="$REPO_ROOT/dist"
PKG_NAME="potato"

# 目标矩阵：rust target | 平台标识 | 归档扩展名 | 构建方式（zig / native）
TARGETS=(
  "x86_64-unknown-linux-musl|linux-amd64|tar.gz|zig"
  "aarch64-unknown-linux-musl|linux-arm64|tar.gz|zig"
  "x86_64-apple-darwin|darwin-amd64|tar.gz|native"
  "aarch64-apple-darwin|darwin-arm64|tar.gz|native"
  "x86_64-pc-windows-gnullvm|windows-amd64|zip|zig"
  "aarch64-pc-windows-gnullvm|windows-arm64|zip|zig"
)

# ---------- 版本号 ----------
workspace_version() {
  awk '
    /^\[workspace\.package\]/ { in_section = 1; next }
    /^\[/ { in_section = 0 }
    in_section && /^version[[:space:]]*=/ {
      gsub(/[[:space:]"]/, "", $0)
      sub(/^version=/, "", $0)
      print
      exit
    }
  ' Cargo.toml
}

detect_version() {
  if [[ -n "${VERSION:-}" ]]; then
    printf '%s' "$VERSION"
    return
  fi
  local raw=""
  raw="$(git describe --tags --always --dirty 2>/dev/null || true)"
  # 只有裸 commit hash（仓库没有 tag）时退回 workspace 版本
  if [[ -z "$raw" || "$raw" =~ ^[0-9a-f]{7,40}(-dirty)?$ ]]; then
    printf '%s' "$(workspace_version)"
    return
  fi
  printf '%s' "$raw"
}

VERSION="$(detect_version)"
VERSION="${VERSION#v}"
# 去掉归档文件名里不合法的字符（/ 等）
VERSION="$(printf '%s' "$VERSION" | tr '/ ' '--' | tr -c 'A-Za-z0-9._-' '-')"

# ---------- 前端产物 ----------
ensure_web_dist() {
  if [[ -f web/dist/index.html ]]; then
    echo "==> web/dist 已存在，跳过前端构建"
    return
  fi
  if ! command -v bun >/dev/null 2>&1; then
    echo "!! 未找到 bun，无法构建 web/dist。安装：curl -fsSL https://bun.sh/install | bash" >&2
    exit 1
  fi
  echo "==> web/dist 缺失，构建前端（bun run build）"
  (cd web && bun run build)
}

# ---------- 工具链探测 ----------
have_zig=0
have_zigbuild=0
if command -v zig >/dev/null 2>&1; then have_zig=1; fi
if cargo zigbuild --help >/dev/null 2>&1; then have_zigbuild=1; fi

target_installed() {
  rustup target list --installed 2>/dev/null | grep -qx "$1"
}

# ---------- 包内固定文件 ----------
write_config_example() {
  local path="$1"
  cat >"$path" <<'EOF'
# potato 配置示例：把本文件改名为 config.toml 后按需修改。
# 配置只来自 TOML 文件（启动时第一个命令行参数），不读取环境变量；
# 未在文件中出现的字段使用内置默认值。

[server]
# 监听地址与端口；0.0.0.0 表示监听所有网卡。
listen = "0.0.0.0:8080"

[database]
# SQLite 数据文件路径，相对路径以启动时的当前目录为基准。
# 也可配置 postgres:// 或 mysql:// 连接串。
dsn = "sqlite://data/exam.db"
# 库文件不存在时自动创建（含上层目录）。
create_if_missing = true

[log]
# text = 单行文本日志；json = 单行 JSON。
format = "text"
EOF
}

write_readme() {
  local path="$1" platform="$2"
  cat >"$path" <<EOF
potato 培训考试系统 —— ${VERSION} / ${platform}
=================================================

一、包内文件
  server(.exe)           HTTP 服务进程（管理端 + 考生端 + 内嵌前端静态资源）
  job(.exe)              命令行任务进程，见下文
  config.toml.example    配置示例，复制为 config.toml 后修改
  README.txt             本说明

二、启动服务
  1. cp config.toml.example config.toml
  2. 按需修改 [server] listen（默认 0.0.0.0:8080）与 [database] dsn
  3. ./server config.toml

  不传配置文件时使用内置默认值（standalone + SQLite，库文件为当前目录的 exam.db）。
  首次启动会自动建表；默认没有管理员账号，打开页面会进入 #/init 初始化向导。

  监听端口：由 [server] listen 决定，默认 8080；请确保该端口对使用者可达。
  数据目录：SQLite 时由 [database] dsn 决定（相对路径相对启动目录），
            默认 sqlite://data/exam.db，即启动目录下的 data/exam.db；
            该文件是唯一的数据落地点，备份它即可。

三、job 用法
  ./job check-config config.toml   校验配置文件（cluster 模式会检查数据库类型与 Redis）
  ./job settle-expired config.toml 结算已到期但未交卷的考试
  ./job score config.toml          处理待判分队列（主观题补判、重算成绩）

  以上命令均需在 server 未运行时执行，避免争抢任务锁。

四、配置来源
  配置只来自 TOML 文件（启动参数传入的路径），不读取任何环境变量。
  唯一例外是日志级别 RUST_LOG（未设置时为 info）。

五、关于静态资源
  管理端与考生端前端（web/dist）已在编译期通过 rust-embed 内嵌进 server 二进制，
  部署时不需要额外的静态文件目录，也不需要 nginx 之类的反代来做静态托管。

六、平台说明
  linux-amd64 / linux-arm64    musl 静态链接，单文件可直接运行，无需系统 glibc
  darwin-amd64 / darwin-arm64  macOS 原生动态链接，需在对应架构的 macOS 上运行
  windows-amd64 / windows-arm64  gnullvm（LLVM/MinGW 工具链，UCRT 由 Windows 10+ 自带，无需安装 VC++ 运行库）
EOF
}

# ---------- 单个目标 ----------
stage_dir=""
cleanup() {
  if [[ -n "$stage_dir" && -d "$stage_dir" ]]; then rm -rf "$stage_dir"; fi
}
trap cleanup EXIT

declare -a R_TARGET=() R_PLATFORM=() R_STATUS=() R_ARTIFACT=() R_SIZE=() R_NOTE=()

record() { # target platform status artifact size note
  R_TARGET+=("$1")
  R_PLATFORM+=("$2")
  R_STATUS+=("$3")
  R_ARTIFACT+=("$4")
  R_SIZE+=("$5")
  R_NOTE+=("$6")
}

skip_reason_for() { # target builder
  local target="$1" builder="$2"
  if [[ "$builder" == "zig" ]]; then
    if [[ $have_zig -eq 0 ]]; then echo "缺少 zig（brew install zig）"; return 0; fi
    if [[ $have_zigbuild -eq 0 ]]; then echo "缺少 cargo-zigbuild（cargo install cargo-zigbuild）"; return 0; fi
  fi
  if ! target_installed "$target"; then echo "缺少 rust target（rustup target add ${target}）"; return 0; fi
  return 1
}

build_target() { # target builder
  local target="$1" builder="$2"
  local -a cmd
  if [[ "$builder" == "native" ]]; then
    cmd=(cargo build --release --target "$target" -p potato-api --bin server --bin job)
  else
    cmd=(cargo zigbuild --release --target "$target" -p potato-api --bin server --bin job)
  fi
  # Windows gnullvm：rustc 自带的 self-contained 目录不含 libunwind，
  # 需显式链接 zig(mingw) 提供的 libunwind，否则报 _Unwind_* 未定义。
  if [[ "$target" == *windows* ]]; then
    env RUSTFLAGS="${RUSTFLAGS:-} -C link-arg=-lunwind" "${cmd[@]}"
  else
    "${cmd[@]}"
  fi
}

package_target() { # rust target platform ext builder
  local target="$1" platform="$2" ext="$3" builder="$4"

  local objdir=""
  local reason=""
  if reason="$(skip_reason_for "$target" "$builder")"; then
    echo "-- 跳过 ${platform}（${target}）：${reason}" >&2
    record "$target" "$platform" "skipped" "-" "-" "$reason"
    return 0
  fi

  echo "==> 构建 ${platform}（${target}，${builder}）"
  if ! build_target "$target" "$builder" 2>&1 | tail -n 40; then
    # aarch64-apple-darwin 用原生 cargo 链接失败时回退 zigbuild
    if [[ "$builder" == "native" ]] && [[ $have_zig -eq 1 && $have_zigbuild -eq 1 ]]; then
      echo "-- 原生构建 $target 失败，回退 cargo zigbuild" >&2
      if ! cargo zigbuild --release --target "$target" -p potato-api --bin server --bin job 2>&1 | tail -n 40; then
        record "$target" "$platform" "failed" "-" "-" "cargo build 与 cargo zigbuild 均失败（见上方日志）"
        return 0
      fi
    else
      record "$target" "$platform" "failed" "-" "-" "构建命令失败（见上方日志）"
      return 0
    fi
  fi

  objdir="$REPO_ROOT/target/$target/release"
  local server_bin="$objdir/server" job_bin="$objdir/job"
  if [[ "$ext" == "zip" ]]; then
    server_bin="$objdir/server.exe"
    job_bin="$objdir/job.exe"
  fi
  if [[ ! -f "$server_bin" || ! -f "$job_bin" ]]; then
    record "$target" "$platform" "failed" "-" "-" "构建产物缺失：$(basename "$server_bin") / $(basename "$job_bin")"
    return 0
  fi

  # 架构校验（记录到日志）
  echo "-- 架构校验 $platform"
  file "$server_bin" "$job_bin"

  stage_dir="$(mktemp -d "${TMPDIR:-/tmp}/potato-pkg.XXXXXX")"
  cp "$server_bin" "$stage_dir/"
  cp "$job_bin" "$stage_dir/"
  write_config_example "$stage_dir/config.toml.example"
  write_readme "$stage_dir/README.txt" "$platform"

  local out="$DIST/$PKG_NAME-$VERSION-$platform.$ext"
  rm -f "$out"
  if [[ "$ext" == "zip" ]]; then
    (cd "$stage_dir" && zip -q -X "$out" \
      "$(basename "$server_bin")" "$(basename "$job_bin")" config.toml.example README.txt)
  else
    tar -czf "$out" -C "$stage_dir" server job config.toml.example README.txt
  fi
  rm -rf "$stage_dir"
  stage_dir=""

  local size
  size="$(du -h "$out" | awk '{print $1}')"
  echo "-- 已生成 ${out}（${size}）"
  record "$target" "$platform" "ok" "$out" "$size" "-"
}

main() {
  ensure_web_dist
  mkdir -p "$DIST"

  echo "==> 版本：$VERSION"
  echo "==> 输出目录：$DIST"
  echo "==> 尺寸压缩包不会被 git 跟踪（dist/ 已忽略）"

  local entry target platform ext builder
  local only=("$@")
  for entry in "${TARGETS[@]}"; do
    IFS='|' read -r target platform ext builder <<<"$entry"
    if (( ${#only[@]} > 0 )); then
      local wanted=0 one
      for one in "${only[@]}"; do
        if [[ "$one" == "$target" || "$one" == "$platform" ]]; then wanted=1; fi
      done
      if [[ $wanted -eq 0 ]]; then continue; fi
    fi
    package_target "$target" "$platform" "$ext" "$builder"
  done

  # ---------- 汇总 ----------
  printf '\n%-34s %-12s %-8s %-10s %s\n' "TARGET" "PLATFORM" "STATUS" "SIZE" "ARTIFACT / 备注"
  printf '%s\n' "----------------------------------------------------------------------------------------"
  local i ok=0 failed=0 skipped=0
  for i in "${!R_TARGET[@]}"; do
    printf '%-34s %-12s %-8s %-10s %s\n' \
      "${R_TARGET[$i]}" "${R_PLATFORM[$i]}" "${R_STATUS[$i]}" "${R_SIZE[$i]}" \
      "$( if [[ "${R_STATUS[$i]}" == "ok" ]]; then echo "${R_ARTIFACT[$i]}"; else echo "${R_NOTE[$i]}"; fi )"
    case "${R_STATUS[$i]}" in
      ok) ok=$((ok + 1)) ;;
      failed) failed=$((failed + 1)) ;;
      skipped) skipped=$((skipped + 1)) ;;
    esac
  done
  printf '%s\n' "----------------------------------------------------------------------------------------"
  echo "成功 $ok / 跳过 $skipped / 失败 $failed"

  if [[ $ok -eq 0 ]]; then
    echo "!! 没有任何目标成功产出" >&2
    return 1
  fi
  return 0
}

main "$@"
