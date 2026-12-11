#!/usr/bin/env bash
#
# 多平台发布打包：linux / darwin / windows × amd64 / arm64，共 6 个目标。
#
# 固定三阶段执行：
#   阶段 1/3  生成配置产物：一次 `just schema`（已是最新则跳过），产出
#             deploy/config.schema.json 与 deploy/config.example.toml。
#   阶段 2/3  编译各平台 server 二进制（仅 WITH_BINARIES=1；默认模式直接跳过）。
#             只编译 server；job 按发布约定不打进包，故不编译。
#   阶段 3/3  统一打包：配置包固定含 config.toml + config.schema.json +
#             README.txt；完整包额外含 server（Windows 为 server.exe）。
#             WITH_BINARIES=1 下编译失败/跳过的目标仍产出配置包，但整体退出码非 0。
#
# 两种模式（just 配方已封装好，优先用 just）：
#   WITH_BINARIES=0（默认，schema-only）——不编译 Rust、不检查交叉编译工具链。
#                                        即 `just dist-config`。
#   WITH_BINARIES=1（with-binaries）——逐目标交叉编译 server 并打入包内；
#                                      即 `just dist`（默认发布入口）。
#
# 环境变量（全部可选，缺省行为与历史一致）：
#   WITH_BINARIES=0|1   是否把 server 打进包（见上）。默认 0。
#   TARGETS=<列表>      只打指定目标，逗号分隔，元素为平台标识或 rust target，
#                       如 TARGETS=linux-amd64,darwin-arm64。缺省=全部 6 个目标。
#   NATIVE=0|1          1 = 对「与当前宿主同平台」的目标改用 cargo build --release
#                       --target <triple>（原生构建，不用 zigbuild）；其余目标仍走
#                       cargo zigbuild。macOS 上 darwin 目标天然满足，Linux / Windows
#                       宿主上对应目标同理。默认 0（全部按矩阵里的构建方式）。
#
# 产物输出到仓库根 dist/（已 gitignore）。
#
# 用法：
#   just dist                        # 默认发布包：含 server（等价于 WITH_BINARIES=1）
#   just dist-config                 # 只打配置包，不含可执行文件（等价于默认 WITH_BINARIES=0）
#   ./scripts/package.sh [target...] # 直连脚本：不传参数表示全部 6 个目标，且默认 schema-only
#   WITH_BINARIES=1 ./scripts/package.sh          # 直连脚本打完整包
#   WITH_BINARIES=1 TARGETS=linux-amd64 ./scripts/package.sh   # 只打一个目标（CI 用法）
#
# with-binaries 缺工具链时只跳过相关目标并提示安装命令，不影响其它目标。
set -euo pipefail

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$REPO_ROOT"

DIST="$REPO_ROOT/dist"
PKG_NAME="potato"
SCHEMA_PATH="deploy/config.schema.json"
EXAMPLE_PATH="deploy/config.example.toml"

# 是否把 server 二进制打进包里；脚本默认 0（无参数直连跑仍是配置包，避免误触发长时间编译）。
# 走 just 时：`just dist` = WITH_BINARIES=1（完整包），`just dist-config` = 0（配置包）。
WITH_BINARIES="${WITH_BINARIES:-0}"
if [[ "$WITH_BINARIES" != "0" && "$WITH_BINARIES" != "1" ]]; then
  echo "!! WITH_BINARIES 只能是 0 或 1（当前：${WITH_BINARIES}）" >&2
  exit 2
fi
if [[ "$WITH_BINARIES" == "1" ]]; then
  MODE="with-binaries"
  MODE_DESC="编译并打入 server，附带 config.schema.json"
else
  MODE="schema-only"
  MODE_DESC="不编译 Rust，仅打入 config.toml / config.schema.json / README.txt"
fi

# 目标矩阵：rust target | 平台标识 | 归档扩展名 | 构建方式（zig / native）
# Windows 用 gnullvm（静态，无 MSVC 运行时 DLL 依赖；macOS / Linux 宿主都用 zig 交叉）。
TARGET_MATRIX=(
  "x86_64-unknown-linux-musl|linux-amd64|tar.gz|zig"
  "aarch64-unknown-linux-musl|linux-arm64|tar.gz|zig"
  "x86_64-apple-darwin|darwin-amd64|tar.gz|native"
  "aarch64-apple-darwin|darwin-arm64|tar.gz|native"
  "x86_64-pc-windows-gnullvm|windows-amd64|zip|zig"
  "aarch64-pc-windows-gnullvm|windows-arm64|zip|zig"
)

# ---------- 可选环境变量 ----------
# TARGETS：逗号分隔的目标筛选；NATIVE：同平台目标改原生构建。
TARGETS_FILTER="${TARGETS:-}"
NATIVE="${NATIVE:-0}"
if [[ "$NATIVE" != "0" && "$NATIVE" != "1" ]]; then
  echo "!! NATIVE 只能是 0 或 1（当前：${NATIVE}）" >&2
  exit 2
fi

# 宿主平台族：用于 NATIVE=1 判断「目标是否与当前宿主同平台」。
host_os() {
  case "$(uname -s)" in
    Darwin) echo darwin ;;
    Linux) echo linux ;;
    MINGW* | MSYS* | CYGWIN*) echo windows ;;
    *) echo unknown ;;
  esac
}
target_os() { # rust target triple
  case "$1" in
    *linux*) echo linux ;;
    *apple-darwin*) echo darwin ;;
    *windows*) echo windows ;;
    *) echo unknown ;;
  esac
}
HOST_OS="$(host_os)"

# 生效矩阵：套用 NATIVE 后的 target / platform / ext / builder
declare -a E_TARGET=() E_PLATFORM=() E_EXT=() E_BUILDER=()
resolve_matrix() {
  local entry target platform ext builder
  for entry in "${TARGET_MATRIX[@]}"; do
    IFS='|' read -r target platform ext builder <<<"$entry"
    if [[ "$NATIVE" == "1" && "$(target_os "$target")" == "$HOST_OS" ]]; then
      builder="native"
    fi
    E_TARGET+=("$target")
    E_PLATFORM+=("$platform")
    E_EXT+=("$ext")
    E_BUILDER+=("$builder")
  done
}
resolve_matrix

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

# ---------- 阶段 1：配置产物 ----------
# 两个产物由 gen_schema 一次生成；justfile 里的 schema 配方带时间戳跳过，已是最新时秒级空转。
ensure_schema() {
  echo "==> 检查 schema 与配置模板（just schema）"
  if command -v just >/dev/null 2>&1; then
    just schema
  else
    echo "-- 未找到 just，直接调用 cargo run -p potato-api --bin gen_schema" >&2
    cargo run --quiet -p potato-api --bin gen_schema
  fi
  local missing=0 path
  for path in "$SCHEMA_PATH" "$EXAMPLE_PATH"; do
    if [[ ! -f "$path" ]]; then
      echo "!! 生成后仍缺少 ${path}" >&2
      missing=1
    fi
  done
  if [[ $missing -ne 0 ]]; then
    exit 1
  fi
}

# ---------- 前端产物（仅 with-binaries 需要，schema-only 不触碰 web/）----------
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

# ---------- 工具链探测（schema-only 完全跳过）----------
have_zig=0
have_zigbuild=0
if [[ "$WITH_BINARIES" == "1" ]]; then
  if command -v zig >/dev/null 2>&1; then have_zig=1; fi
  if cargo zigbuild --help >/dev/null 2>&1; then have_zigbuild=1; fi
fi

target_installed() {
  rustup target list --installed 2>/dev/null | grep -qx "$1"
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

# ---------- 包内固定文件 ----------
# 包内 config.toml 直接复用 gen_schema 生成的 deploy/config.example.toml（打包时改名）。
# 包内 README.txt 只写「怎么用」：不写项目介绍、技术栈、架构。
write_readme_config() { # path platform note
  local path="$1" platform="$2"
  cat >"$path" <<EOF
potato ${VERSION} / ${platform} —— 配置包（不含可执行文件）
=================================================

## 文件说明
- config.toml           全注释配置模板（取消注释即覆盖内置默认值，全不改则用内置默认值）
- config.schema.json    配置文件的 JSON Schema（字段含义 / 默认值 / 取值范围）
- README.txt            本说明

## 使用步骤
1. 按需取消注释并修改 config.toml（[server] listen、[database] dsn、[redis] url 等）；
   config.toml 全部配置项默认被注释，取消注释即覆盖内置默认值
2. 用编辑器关联 config.schema.json（首行 #:schema config.schema.json）获得补全与校验；
   该路径为相对路径，换目录时请把 schema 一起带上
3. 本包未包含可执行文件：需要运行服务时，从对应平台的完整发布包获取 server
   （WITH_BINARIES=1 just dist 生成的同名包），或用 Docker 镜像部署
4. 完整包的两种启动方式（Windows 为 server.exe）：
   方式一（默认配置，开箱即用）：./server
   方式二（使用包内配置模板）：./server config.toml
   方式一使用内置默认值：listen 0.0.0.0:8080、数据库在程序同目录生成 exam.db、standalone、无 Redis、日志 text

## 常用命令
- 本包不含 job 命令行工具，如需数据库迁移 / 超时结算 / 批量判分，
  请使用源码构建或另取 job 产物
- cluster 部署首次启动前必须先执行数据库迁移（server 不会自动迁移）

## 说明
- 配置只来自 TOML 文件（启动时的第一个命令行参数），不读取环境变量（日志级别 RUST_LOG 除外）
- 配置文件不存在或缺少字段时使用内置默认值
- 默认在 server 程序所在目录生成 exam.db（首次启动自动创建），备份该文件即可；显式配置 dsn 时按配置的路径（相对路径相对于启动时的工作目录）
EOF
}

write_readme_binaries() { # path platform
  local path="$1" platform="$2"
  cat >"$path" <<EOF
potato ${VERSION} / ${platform}
=================================================

## 文件说明
- server(.exe)          HTTP 服务进程（管理端 + 考生端 + 内嵌前端静态资源）
- config.toml           全注释配置模板（取消注释即覆盖内置默认值，全不改则用内置默认值）
- config.schema.json    配置文件的 JSON Schema（字段含义 / 默认值 / 取值范围）
- README.txt            本说明

## 使用步骤
1. 方式一（默认配置，开箱即用）：
     ./server
2. 方式二（使用包内配置模板）：
     ./server config.toml                     # Windows：server.exe config.toml
   config.toml 全部配置项默认被注释，取消注释即覆盖内置默认值
3. 方式一使用内置默认值：listen 0.0.0.0:8080、数据库在程序同目录生成 exam.db、
   standalone、无 Redis、日志 text
4. 浏览器访问 http://<本机地址>:8080 ；首次启动自动建表，打开页面进入 #/init 初始化向导
5. 可选：用编辑器关联 config.schema.json（首行 #:schema config.schema.json）获得补全与校验

## 常用命令
- 本包不含 job 命令行工具，如需数据库迁移 / 超时结算 / 批量判分，
  请使用源码构建或另取 job 产物
- cluster 部署首次启动前必须先执行数据库迁移（server 不会自动迁移）

## 说明
- 配置只来自 TOML 文件（启动时的第一个命令行参数），不读取环境变量（日志级别 RUST_LOG 除外）
- 配置文件不存在或缺少字段时使用内置默认值
- 默认在 server 程序所在目录生成 exam.db（首次启动自动创建），备份该文件即可；显式配置 dsn 时按配置的路径（相对路径相对于启动时的工作目录）
- 二进制形态：Linux musl 静态链接；macOS 原生动态链接（需对应架构）；Windows gnullvm
EOF
}

# ---------- 汇总数据结构 ----------
stage_dir=""
cleanup() {
  if [[ -n "$stage_dir" && -d "$stage_dir" ]]; then rm -rf "$stage_dir"; fi
}
trap cleanup EXIT

# 阶段二：按目标索引记录编译结果
declare -a C_STATUS=() C_DETAIL=()
# 阶段三：最终产物
declare -a R_TARGET=() R_PLATFORM=() R_MODE=() R_STATUS=() R_SIZE=() R_NOTE=()

record() { # target platform mode status size note
  R_TARGET+=("$1")
  R_PLATFORM+=("$2")
  R_MODE+=("$3")
  R_STATUS+=("$4")
  R_SIZE+=("$5")
  R_NOTE+=("$6")
}

# ---------- 阶段 2：编译 ----------
# Windows gnullvm：rustc 自带的 self-contained 目录不含 libunwind，
# 需显式链接 zig(mingw) 提供的 libunwind，否则报 _Unwind_* 未定义。
# 判断只看 target triple、不看宿主平台 —— ubuntu 上交叉编译到 windows 时同样生效。
run_build() { # target cmd...
  local target="$1"
  shift
  if [[ "$target" == *windows* ]]; then
    local flags="${RUSTFLAGS:-} -C link-arg=-lunwind"
    echo "-- RUSTFLAGS（${target}）：${flags}"
    env RUSTFLAGS="$flags" "$@"
  else
    echo "-- RUSTFLAGS（${target}）：${RUSTFLAGS:-<未设置>}"
    "$@"
  fi
}

build_server() { # target builder
  local target="$1" builder="$2"
  if [[ "$builder" == "native" ]]; then
    run_build "$target" cargo build --release --target "$target" -p potato-api --bin server
  else
    run_build "$target" cargo zigbuild --release --target "$target" -p potato-api --bin server
  fi
}

compile_target() { # idx target platform ext builder
  local idx="$1" target="$2" platform="$3" ext="$4" builder="$5"
  local reason=""
  if reason="$(skip_reason_for "$target" "$builder")"; then
    echo "-- 跳过 ${platform}（${target}）：${reason}" >&2
    C_STATUS[$idx]="skipped"
    C_DETAIL[$idx]="$reason"
    return 0
  fi

  echo "==> 编译 ${platform}（${target}，${builder}）"
  if ! build_server "$target" "$builder" 2>&1 | tail -n 40; then
    # aarch64-apple-darwin 用原生 cargo 链接失败时回退 zigbuild
    if [[ "$builder" == "native" ]] && [[ $have_zig -eq 1 && $have_zigbuild -eq 1 ]]; then
      echo "-- 原生编译 $target 失败，回退 cargo zigbuild" >&2
      if ! run_build "$target" cargo zigbuild --release --target "$target" -p potato-api --bin server 2>&1 | tail -n 40; then
        C_STATUS[$idx]="failed"
        C_DETAIL[$idx]="cargo build 与 cargo zigbuild 均失败（见上方日志）"
        return 0
      fi
    else
      C_STATUS[$idx]="failed"
      C_DETAIL[$idx]="编译命令失败（见上方日志）"
      return 0
    fi
  fi

  local server_bin="$REPO_ROOT/target/$target/release/server"
  if [[ "$ext" == "zip" ]]; then
    server_bin="$server_bin.exe"
  fi
  if [[ ! -f "$server_bin" ]]; then
    C_STATUS[$idx]="failed"
    C_DETAIL[$idx]="编译产物缺失：$(basename "$server_bin")"
    return 0
  fi

  echo "-- 架构校验 $platform"
  file "$server_bin"

  C_STATUS[$idx]="ok"
  C_DETAIL[$idx]="-"
}

# ---------- 阶段 3：打包 ----------
package_target() { # idx target platform ext
  local idx="$1" target="$2" platform="$3" ext="$4"

  local has_binary=0
  local mode="配置包"
  local note="-"
  if [[ "$WITH_BINARIES" == "1" && "${C_STATUS[$idx]}" == "ok" ]]; then
    has_binary=1
    mode="完整包"
  elif [[ "$WITH_BINARIES" == "1" ]]; then
    note="配置包（二进制缺失：${C_DETAIL[$idx]}）"
  fi

  local server_bin="$REPO_ROOT/target/$target/release/server"
  if [[ "$ext" == "zip" ]]; then
    server_bin="$server_bin.exe"
  fi

  stage_dir="$(mktemp -d "${TMPDIR:-/tmp}/potato-pkg.XXXXXX")"
  # 模板在仓库里叫 deploy/config.example.toml，进包时改名为可直接使用的 config.toml
  cp "$EXAMPLE_PATH" "$stage_dir/config.toml"
  cp "$SCHEMA_PATH" "$stage_dir/config.schema.json"

  local -a files=(config.toml config.schema.json)
  if [[ $has_binary -eq 1 ]]; then
    cp "$server_bin" "$stage_dir/"
    files=("$(basename "$server_bin")" "${files[@]}")
    write_readme_binaries "$stage_dir/README.txt" "$platform"
  else
    write_readme_config "$stage_dir/README.txt" "$platform"
  fi
  files+=(README.txt)

  local out="$DIST/$PKG_NAME-$VERSION-$platform.$ext"
  rm -f "$out"
  if [[ "$ext" == "zip" ]]; then
    (cd "$stage_dir" && zip -q -X "$out" "${files[@]}")
  else
    tar -czf "$out" -C "$stage_dir" "${files[@]}"
  fi
  rm -rf "$stage_dir"
  stage_dir=""

  local size
  size="$(du -h "$out" | awk '{print $1}')"
  echo "-- 已生成 $(basename "$out")（${size}，${mode}）"
  record "$target" "$platform" "$mode" "ok" "$size" "$note"
}

main() {
  mkdir -p "$DIST"

  echo "==> 版本：${VERSION}"
  echo "==> 模式：${MODE}（${MODE_DESC}）"
  echo "==> 目标数：${#E_TARGET[@]}"
  if [[ -n "$TARGETS_FILTER" ]]; then
    echo "==> 目标筛选（TARGETS）：${TARGETS_FILTER}"
  fi
  if [[ "$NATIVE" == "1" ]]; then
    echo "==> 原生构建（NATIVE=1）：宿主 ${HOST_OS} 对应的目标用 cargo build，其余 zigbuild"
  fi
  echo "==> 产物目录：dist/"
  echo "==> 压缩包不会被 git 跟踪（dist/ 已忽略）"

  # 选中的目标索引（TARGETS 环境变量 + 命令行参数，取并集；都为空表示全部）
  local -a selected=()
  local entry target platform ext builder i=0 wanted one
  local -a only=("$@")
  if [[ -n "$TARGETS_FILTER" ]]; then
    local -a from_env=()
    IFS=',' read -r -a from_env <<<"$TARGETS_FILTER"
    local item
    for item in "${from_env[@]}"; do
      # 去掉可能的首尾空格
      item="${item#"${item%%[![:space:]]*}"}"
      item="${item%"${item##*[![:space:]]}"}"
      if [[ -n "$item" ]]; then only+=("$item"); fi
    done
  fi
  for entry in "${E_TARGET[@]}"; do
    target="${E_TARGET[$i]}"
    platform="${E_PLATFORM[$i]}"
    if (( ${#only[@]} > 0 )); then
      wanted=0
      for one in "${only[@]}"; do
        if [[ "$one" == "$target" || "$one" == "$platform" ]]; then wanted=1; fi
      done
      if [[ $wanted -eq 0 ]]; then i=$((i + 1)); continue; fi
    fi
    selected+=("$i")
    i=$((i + 1))
  done
  if (( ${#selected[@]} == 0 )); then
    echo "!! TARGETS / 参数没有匹配到任何目标：${only[*]:-<空>}" >&2
    echo "-- 可用平台标识：${E_PLATFORM[*]}" >&2
    return 1
  fi
  echo "==> 本次目标数：${#selected[@]}"

  # ---------- 阶段 1/3 ----------
  echo
  echo "=== 阶段 1/3：生成配置产物（schema + 示例模板）==="
  ensure_schema

  # ---------- 阶段 2/3 ----------
  echo
  echo "=== 阶段 2/3：编译二进制 ==="
  local idx ok=0 skipped=0 failed=0
  if [[ "$WITH_BINARIES" == "1" ]]; then
    echo "==> 只编译 server（逐目标）；未编译 job（按发布约定不进包）"
    ensure_web_dist
    for idx in "${selected[@]}"; do
      target="${E_TARGET[$idx]}"
      platform="${E_PLATFORM[$idx]}"
      ext="${E_EXT[$idx]}"
      builder="${E_BUILDER[$idx]}"
      compile_target "$idx" "$target" "$platform" "$ext" "$builder"
    done
    for idx in "${!C_STATUS[@]}"; do
      case "${C_STATUS[$idx]}" in
        ok) ok=$((ok + 1)) ;;
        skipped) skipped=$((skipped + 1)) ;;
        failed) failed=$((failed + 1)) ;;
      esac
    done
    echo "-- 编译汇总：成功 ${ok} / 跳过 ${skipped} / 失败 ${failed}"
    for idx in "${!C_STATUS[@]}"; do
      platform="${E_PLATFORM[$idx]}"
      printf '   %-12s %-8s %s\n' "$platform" "${C_STATUS[$idx]}" "${C_DETAIL[$idx]}"
    done
    echo "-- 仅编译 server；未编译 job（按发布约定不进包）"
  else
    echo "==> 跳过二进制编译（schema-only 模式，配置包不含可执行文件）"
    for idx in "${selected[@]}"; do
      C_STATUS[$idx]="skipped"
      C_DETAIL[$idx]="schema-only 模式未编译"
    done
  fi

  # ---------- 阶段 3/3 ----------
  echo
  echo "=== 阶段 3/3：打包 ==="
  for idx in "${selected[@]}"; do
    target="${E_TARGET[$idx]}"
    platform="${E_PLATFORM[$idx]}"
    ext="${E_EXT[$idx]}"
    echo "==> 打包 ${platform}"
    package_target "$idx" "$target" "$platform" "$ext"
  done

  # ---------- 最终汇总 ----------
  printf '\n模式: %s（%s）\n' "${MODE}" "${MODE_DESC}"
  printf '\n%-34s %-12s %-10s %-8s %-8s %s\n' \
    "TARGET" "PLATFORM" "MODE" "STATUS" "SIZE" "说明"
  printf '%s\n' "----------------------------------------------------------------------------------------------------"
  local ok_n=0 failed_n=0
  for i in "${!R_TARGET[@]}"; do
    printf '%-34s %-12s %-10s %-8s %-8s %s\n' \
      "${R_TARGET[$i]}" "${R_PLATFORM[$i]}" "${R_MODE[$i]}" "${R_STATUS[$i]}" \
      "${R_SIZE[$i]}" "${R_NOTE[$i]}"
    case "${R_STATUS[$i]}" in
      ok) ok_n=$((ok_n + 1)) ;;
      failed) failed_n=$((failed_n + 1)) ;;
    esac
  done
  printf '%s\n' "----------------------------------------------------------------------------------------------------"
  echo "成功 ${ok_n} / 失败 ${failed_n}"

  # 退出码：全部失败、或有目标编译失败/跳过（完整包不齐）时报错
  local binary_missing=0
  if [[ "$WITH_BINARIES" == "1" ]]; then
    for idx in "${selected[@]}"; do
      if [[ "${C_STATUS[$idx]}" != "ok" ]]; then binary_missing=1; fi
    done
  fi
  if [[ $ok_n -eq 0 ]]; then
    echo "!! 没有任何目标成功产出" >&2
    return 1
  fi
  if [[ $failed_n -gt 0 || $binary_missing -eq 1 ]]; then
    echo "!! 完整包不齐：有目标编译失败或被跳过（配置包已生成，见上表说明）" >&2
    return 1
  fi
  return 0
}

main "$@"
