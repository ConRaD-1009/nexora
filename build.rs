//! 声明数据库迁移文件的构建依赖，迁移变更时重新生成二进制内嵌的迁移清单。

fn main() {
    println!("cargo:rerun-if-changed=migrations");
}
