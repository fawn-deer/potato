//! 监听前端构建产物变化，触发 rust-embed 重新嵌入。

fn main() {
    println!("cargo:rerun-if-changed=../../web/dist");
}
