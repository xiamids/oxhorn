//! 开发辅助工具：把文档导入到指定 SQLite 数据库中
//! 用法：cargo run --example import_cli -- <db_path> <文件或文件夹>...

use chapterly_lib::{db, library};
use std::path::Path;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 3 {
        eprintln!("用法: import_cli <db_path> <文件或文件夹>...");
        std::process::exit(1);
    }
    let conn = db::open(Path::new(&args[1])).expect("无法打开数据库");
    let report = library::import_paths(&conn, &args[2..]);
    println!("{}", serde_json::to_string_pretty(&report).unwrap());
}
