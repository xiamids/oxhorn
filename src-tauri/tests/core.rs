use chapterly_lib::{db, knowledge, library, models::*, parser, videos};
use std::fs;
use std::io::Write;

fn setup_sample_dir() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    // 一级文件夹 → 二级文件 → 三级标题
    let folder = root.join("Rust 基础");
    fs::create_dir_all(folder.join("子目录")).unwrap();
    fs::write(
        folder.join("所有权.md"),
        "# 第一章 所有权\n\nRust 的所有权（Ownership）是内存安全的基础。\n\n## 1.1 借用与生命周期\n\n借用检查器通过生命周期标注保证引用有效。\n\n### 1.1.1 闭包\n\n闭包可以捕获环境变量，`FnOnce` 只能调用一次。\n",
    )
    .unwrap();
    fs::write(
        root.join("并发.txt"),
        "第一章 线程基础\n线程之间共享数据需要互斥锁。\n\n第二章 异步编程\n异步任务由 Tokio 运行时调度，Future 需要被 poll。\n",
    )
    .unwrap();
    // 子目录中的第二个文件，同样包含“所有权”，用于跨文档测试
    fs::write(
        folder.join("子目录").join("进阶.md"),
        "# 所有权进阶\n\n在函数间移动所有权会导致原变量失效。\n\n# 生命周期进阶\n\n生命周期参数帮助编译器理解引用关系。\n",
    )
    .unwrap();
    dir
}

fn make_docx(path: &std::path::Path) {
    let file = fs::File::create(path).unwrap();
    let mut zip = zip::ZipWriter::new(file);
    let xml = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
<w:body>
<w:p><w:pPr><w:pStyle w:val="Heading1"/></w:pPr><w:r><w:t>第一章 绪论</w:t></w:r></w:p>
<w:p><w:r><w:t>这是 DOCX 的正文段落，介绍泛型与迭代器。</w:t></w:r></w:p>
<w:p><w:pPr><w:pStyle w:val="Heading2"/></w:pPr><w:r><w:t>1.1 泛型</w:t></w:r></w:p>
<w:p><w:r><w:t>泛型允许代码在多种类型上复用。</w:t></w:r></w:p>
</w:body>
</w:document>"#;
    let options = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    zip.start_file("word/document.xml", options).unwrap();
    zip.write_all(xml.as_bytes()).unwrap();
    zip.finish().unwrap();
}

#[test]
fn test_markdown_chapter_parsing() {
    let text = "# 第一章 所有权\n\n正文一。\n\n## 1.1 借用\n\n正文二。\n";
    let p = parser::text::parse_markdown("测试", text);
    assert!(!p.plain);
    assert_eq!(p.sections.len(), 2);
    assert_eq!(p.sections[0].title, "第一章 所有权");
    assert_eq!(p.sections[0].level, 1);
    assert!(p.sections[0].content.contains("正文一"));
    assert_eq!(p.sections[1].title, "1.1 借用");
    assert_eq!(p.sections[1].level, 2);
    assert_eq!(p.sections[1].content, "正文二。");
}

#[test]
fn test_txt_heuristic_parsing() {
    let text = "第一章 线程基础\n线程之间共享数据需要互斥锁。\n\n第二章 异步编程\n异步任务由运行时调度。\n";
    let p = parser::text::parse_txt("并发", text);
    assert!(!p.plain);
    assert_eq!(p.sections.len(), 2);
    assert_eq!(p.sections[0].title, "第一章 线程基础");
    assert_eq!(p.sections[1].title, "第二章 异步编程");
    assert!(p.sections[1].content.contains("异步任务"));
}

#[test]
fn test_plain_txt_fallback() {
    let text = "这是一段没有章节标题的普通文本。\n第二行仍是正文。";
    let p = parser::text::parse_txt("随手记", text);
    assert!(p.plain);
    assert_eq!(p.sections.len(), 1);
    assert_eq!(p.sections[0].title, "随手记");
    assert!(p.sections[0].content.contains("普通文本"));
}

#[test]
fn test_docx_parsing() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("样例.docx");
    make_docx(&path);
    let p = parser::parse_file(&path).unwrap();
    assert_eq!(p.format, "docx");
    assert!(!p.plain);
    assert_eq!(p.sections.len(), 2);
    assert_eq!(p.sections[0].title, "第一章 绪论");
    assert!(p.sections[0].content.contains("泛型与迭代器"));
    assert_eq!(p.sections[1].title, "1.1 泛型");
    assert_eq!(p.sections[1].level, 2);
}

#[test]
fn test_folder_import_tree_levels() {
    let dir = setup_sample_dir();
    let conn = db::open_in_memory().unwrap();
    let report = library::import_paths(&conn, &[dir.path().to_string_lossy().to_string()]);
    assert!(report.errors.is_empty(), "import errors: {:?}", report.errors);
    assert_eq!(report.imported.len(), 3);
    assert_eq!(report.skipped.len(), 0);

    let trees = library::get_trees(&conn).unwrap();
    assert_eq!(trees.len(), 3);

    // 所有权.md：一级文件夹 → 二级文件 → 三级标题
    let own_tree = trees.iter().find(|t| t.document.title == "所有权").unwrap();
    let root = &own_tree.chapters[0];
    assert_eq!(root.title, "Rust 基础");
    assert_eq!(root.level, 1);
    let file_node = &root.children[0];
    assert_eq!(file_node.title, "所有权");
    assert_eq!(file_node.level, 2);
    let first_heading = &file_node.children[0];
    assert_eq!(first_heading.title, "第一章 所有权");
    assert_eq!(first_heading.level, 3);
    assert_eq!(first_heading.children[0].title, "1.1 借用与生命周期");
    assert_eq!(first_heading.children[0].children[0].title, "1.1.1 闭包");

    // 重复导入应被跳过
    let again = library::import_paths(&conn, &[dir.path().to_string_lossy().to_string()]);
    assert_eq!(again.imported.len(), 0);
    assert_eq!(again.skipped.len(), 3);
}

#[test]
fn test_annotations_shared_across_documents() {
    let dir = setup_sample_dir();
    let conn = db::open_in_memory().unwrap();
    library::import_paths(&conn, &[dir.path().to_string_lossy().to_string()]);

    let trees = library::get_trees(&conn).unwrap();
    let tree_a = trees.iter().find(|t| t.document.title == "所有权").unwrap();
    let tree_b = trees.iter().find(|t| t.document.title == "进阶").unwrap();
    let chapter_a = tree_a.chapters[0].children[0].children[0].id;
    let chapter_b = tree_b.chapters[0].children[0].children[0].id;

    // 文档 A 中应自动识别到“所有权”知识点
    let kps = knowledge::list_kps(&conn, Some("所有权")).unwrap();
    let kp = kps.iter().find(|k| k.normalized == "所有权").expect("未识别到知识点：所有权");
    assert!(kp.occurrence_count >= 2, "知识点应同时出现在两篇文档中");

    // 在文档 A 添加全局难懂点标注
    let ann = knowledge::add_annotation(&conn, kp.id, "explain", "所有权决定谁负责释放资源", "global", Some(chapter_a)).unwrap();
    assert_eq!(ann.scope, "global");

    // 打开文档 B 的同一知识点：悬浮卡片立即可见该标注
    let card_b = knowledge::get_kp_card(&conn, kp.id, chapter_b).unwrap();
    assert!(card_b.annotations.iter().any(|a| a.body.contains("谁负责释放资源")));
    assert!(card_b.related_chapters.iter().any(|c| c.chapter_id == chapter_a));
    assert!(card_b.related_chapters.iter().any(|c| c.chapter_id == chapter_b));

    // 文档 B 的正文高亮片段应标记为“已有标注”
    let detail_b = library::get_chapter_detail(&conn, chapter_b).unwrap();
    let seg = detail_b.segments.iter().find(|s| s.kp_id == Some(kp.id)).expect("文档 B 正文应高亮该知识点");
    assert!(seg.annotated);
    assert_eq!(seg.text, "所有权");

    // 限定文档范围的标注只在文档 A 可见
    let ann_doc = knowledge::add_annotation(&conn, kp.id, "pitfall", "仅文档 A 可见的提示", "document", Some(chapter_a)).unwrap();
    assert_eq!(ann_doc.scope, "document");
    let card_a = knowledge::get_kp_card(&conn, kp.id, chapter_a).unwrap();
    assert!(card_a.annotations.iter().any(|a| a.body.contains("仅文档 A")));
    let card_b2 = knowledge::get_kp_card(&conn, kp.id, chapter_b).unwrap();
    assert!(!card_b2.annotations.iter().any(|a| a.body.contains("仅文档 A")));

    // 手动在文档 A 中创建新知识点，正文立即高亮
    let created = knowledge::create_kp_from_selection(&conn, chapter_a, "内存安全的基础", None).unwrap();
    assert_eq!(created.normalized, "内存安全的基础");
    let detail_a = library::get_chapter_detail(&conn, chapter_a).unwrap();
    assert!(detail_a.segments.iter().any(|s| s.kp_id == Some(created.id)));
    // 手动创建的知识点同样出现在 occurrences 中，可按关联章节查看
    let card_created = knowledge::get_kp_card(&conn, created.id, chapter_a).unwrap();
    assert!(card_created.related_chapters.iter().any(|c| c.chapter_id == chapter_a));
}

#[test]
fn test_chapter_rename_merge_split_and_status() {
    let dir = setup_sample_dir();
    let conn = db::open_in_memory().unwrap();
    library::import_paths(&conn, &[dir.path().to_string_lossy().to_string()]);
    let trees = library::get_trees(&conn).unwrap();
    let tree = trees.iter().find(|t| t.document.title == "并发").unwrap();
    let ch1 = tree.chapters[0].id;
    let ch2 = tree.chapters[1].id;

    library::rename_chapter(&conn, ch1, "线程基础（改名）").unwrap();
    library::set_chapter_status(&conn, ch1, "learning").unwrap();
    let d1 = library::get_chapter_detail(&conn, ch1).unwrap();
    assert_eq!(d1.title, "线程基础（改名）");
    assert_eq!(d1.status, "learning");

    let merged_id = library::merge_with_next(&conn, ch1).unwrap();
    assert_eq!(merged_id, ch1);
    let merged = library::get_chapter_detail(&conn, ch1).unwrap();
    assert!(merged.content.contains("互斥锁") && merged.content.contains("运行时调度"));
    let trees2 = library::get_trees(&conn).unwrap();
    let tree2 = trees2.iter().find(|t| t.document.title == "并发").unwrap();
    assert_eq!(tree2.chapters.len(), 1);
    assert!(tree2.chapters.iter().all(|c| c.id != ch2));

    // 拆分：第 2 段（索引 1）之后拆出新章节
    let paras = merged.paragraphs;
    assert!(paras.len() >= 2);
    let new_id = library::split_chapter_at_paragraph(&conn, ch1, 1).unwrap();
    let d_new = library::get_chapter_detail(&conn, new_id).unwrap();
    assert!(d_new.title.ends_with("（续）"));
    let d_old = library::get_chapter_detail(&conn, ch1).unwrap();
    assert!(!d_old.content.contains(&d_new.content));
    let trees3 = library::get_trees(&conn).unwrap();
    let tree3 = trees3.iter().find(|t| t.document.title == "并发").unwrap();
    assert_eq!(tree3.chapters.len(), 2);
    assert_eq!(tree3.chapters[1].id, new_id);

    // 不合法拆分位置
    assert!(library::split_chapter_at_paragraph(&conn, ch1, 0).is_err());
}

#[test]
fn test_full_text_search() {
    let dir = setup_sample_dir();
    let conn = db::open_in_memory().unwrap();
    library::import_paths(&conn, &[dir.path().to_string_lossy().to_string()]);
    let hits = chapterly_lib::search::search_chapters(&conn, "互斥锁", 20).unwrap();
    assert!(!hits.is_empty());
    assert!(hits[0].snippet.contains("互斥锁"));
    let title_hits = chapterly_lib::search::search_chapters(&conn, "异步编程", 20).unwrap();
    assert!(title_hits.iter().any(|h| h.match_field == "title"));
    assert!(chapterly_lib::search::search_chapters(&conn, "不存在的词xyz", 20).unwrap().is_empty());
}

#[test]
fn test_video_bind_and_manual_link() {
    let dir = setup_sample_dir();
    let conn = db::open_in_memory().unwrap();
    library::import_paths(&conn, &[dir.path().to_string_lossy().to_string()]);
    let trees = library::get_trees(&conn).unwrap();
    let ch = trees.iter().find(|t| t.document.title == "并发").unwrap().chapters[0].id;
    let client = videos::http_client();
    // 无网络也能根据 BV 号兜底生成候选（这里用非法但格式正确的 BV 号，可能拿不到元数据）
    let candidate = videos::resolve_video_input(&client, "https://www.bilibili.com/video/BV1xx411c7mD").unwrap();
    assert_eq!(candidate.platform, "bilibili");
    assert_eq!(candidate.platform_video_id, "BV1xx411c7mD");
    let bound = videos::bind_video(&conn, ch, &candidate).unwrap();
    assert_eq!(bound.state, "bound");
    let listed = videos::list_chapter_videos(&conn, ch).unwrap();
    assert_eq!(listed.len(), 1);
    videos::set_video_state(&conn, ch, bound.video.id, "blocked").unwrap();
    assert!(videos::list_chapter_videos(&conn, ch).unwrap().is_empty());
    videos::remove_chapter_video(&conn, ch, bound.video.id).unwrap();
    assert_eq!(videos::list_chapter_videos(&conn, ch).unwrap().len(), 0);
    assert!(videos::resolve_video_input(&client, "not a link").is_err());
}

fn make_epub(path: &std::path::Path) {
    let file = fs::File::create(path).unwrap();
    let mut zip = zip::ZipWriter::new(file);
    let stored = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    let deflated = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    zip.start_file("mimetype", stored).unwrap();
    zip.write_all(b"application/epub+zip").unwrap();
    zip.start_file("META-INF/container.xml", deflated).unwrap();
    zip.write_all(r#"<?xml version="1.0"?><container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container"><rootfiles><rootfile full-path="OEBPS/content.opf" media-type="application/oebps-package+xml"/></rootfiles></container>"#.as_bytes()).unwrap();
    zip.start_file("OEBPS/content.opf", deflated).unwrap();
    zip.write_all(r#"<?xml version="1.0" encoding="UTF-8"?><package xmlns="http://www.idpf.org/2007/opf" version="2.0"><manifest><item id="ncx" href="toc.ncx" media-type="application/x-dtbncx+xml"/><item id="c1" href="ch1.xhtml" media-type="application/xhtml+xml"/><item id="c2" href="ch2.xhtml" media-type="application/xhtml+xml"/></manifest><spine toc="ncx"><itemref idref="c1"/><itemref idref="c2"/></spine></package>"#.as_bytes()).unwrap();
    zip.start_file("OEBPS/toc.ncx", deflated).unwrap();
    zip.write_all(r#"<?xml version="1.0"?><ncx xmlns="http://www.daisy.org/z3986/2005/ncx/"><navMap><navPoint id="p1"><navLabel><text>第一章 电子书基础</text></navLabel><content src="ch1.xhtml"/></navPoint><navPoint id="p2"><navLabel><text>第二章 章节解析</text></navLabel><content src="ch2.xhtml"/></navPoint></navMap></ncx>"#.as_bytes()).unwrap();
    zip.start_file("OEBPS/ch1.xhtml", deflated).unwrap();
    zip.write_all(r#"<?xml version="1.0" encoding="UTF-8"?><html xmlns="http://www.w3.org/1999/xhtml"><head><title>ch1</title></head><body><h1>第一章 电子书基础</h1><p>EPUB 使用 <em>ZIP</em> 容器封装 XHTML 与资源文件。</p><p>阅读顺序由 OPF 中的 spine 决定，目录信息保存在 NCX 或 nav 文档中。</p></body></html>"#.as_bytes()).unwrap();
    zip.start_file("OEBPS/ch2.xhtml", deflated).unwrap();
    zip.write_all(r#"<?xml version="1.0" encoding="UTF-8"?><html xmlns="http://www.w3.org/1999/xhtml"><head><title>ch2</title></head><body><h1>第二章 章节解析</h1><h2>2.1 标题识别</h2><p>解析器按 h1-h6 生成章节树，并把段落作为正文。</p></body></html>"#.as_bytes()).unwrap();
    zip.finish().unwrap();
}

#[test]
fn test_epub_parsing() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("样例.epub");
    make_epub(&path);
    let p = parser::parse_file(&path).unwrap();
    assert_eq!(p.format, "epub");
    assert!(!p.plain);
    assert_eq!(p.sections.len(), 3, "sections: {:?}", p.sections.iter().map(|s| &s.title).collect::<Vec<_>>());
    assert_eq!(p.sections[0].title, "第一章 电子书基础");
    assert_eq!(p.sections[0].level, 1);
    assert!(p.sections[0].content.contains("ZIP 容器"));
    assert_eq!(p.sections[1].title, "第二章 章节解析");
    assert_eq!(p.sections[2].title, "2.1 标题识别");
    assert_eq!(p.sections[2].level, 2);

    // 目录回退：把 h1 去掉后，用 NCX 的章节标题
    let file = fs::File::create(&path).unwrap();
    let mut zip = zip::ZipWriter::new(file);
    let deflated = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    let stored = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    zip.start_file("mimetype", stored).unwrap(); zip.write_all(b"application/epub+zip").unwrap();
    zip.start_file("META-INF/container.xml", deflated).unwrap();
    zip.write_all(r#"<container><rootfiles><rootfile full-path="OEBPS/content.opf"/></rootfiles></container>"#.as_bytes()).unwrap();
    zip.start_file("OEBPS/content.opf", deflated).unwrap();
    zip.write_all(r#"<package><manifest><item id="ncx" href="toc.ncx" media-type="application/x-dtbncx+xml"/><item id="c1" href="ch1.xhtml" media-type="application/xhtml+xml"/><item id="c2" href="ch2.xhtml" media-type="application/xhtml+xml"/></manifest><spine><itemref idref="c1"/><itemref idref="c2"/></spine></package>"#.as_bytes()).unwrap();
    zip.start_file("OEBPS/toc.ncx", deflated).unwrap();
    zip.write_all(r#"<ncx><navMap><navPoint><navLabel><text>第一章 无标题章节</text></navLabel><content src="ch1.xhtml"/></navPoint><navPoint><navLabel><text>第二章 另一章</text></navLabel><content src="ch2.xhtml"/></navPoint></navMap></ncx>"#.as_bytes()).unwrap();
    zip.start_file("OEBPS/ch1.xhtml", deflated).unwrap();
    zip.write_all(r#"<html><head><title>c1</title></head><body><p>第一段内容。</p></body></html>"#.as_bytes()).unwrap();
    zip.start_file("OEBPS/ch2.xhtml", deflated).unwrap();
    zip.write_all(r#"<html><head><title>c2</title></head><body><p>第二段内容。</p></body></html>"#.as_bytes()).unwrap();
    zip.finish().unwrap();
    let p2 = parser::parse_file(&path).unwrap();
    assert_eq!(p2.sections.len(), 2);
    assert_eq!(p2.sections[0].title, "第一章 无标题章节");
    assert!(p2.sections[0].content.contains("第一段内容"));
    assert_eq!(p2.sections[1].title, "第二章 另一章");
}

#[test]
fn test_fb2_parsing() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("样例.fb2");
    let xml = r#"<?xml version="1.0" encoding="utf-8"?>
<FictionBook xmlns="http://www.gribuser.ru/xml/fictionbook/2.0">
<description><title-info><book-title>测试书</book-title></title-info></description>
<body>
<section><title><p>第一部 启程</p></title><p>这是第一部的内容。</p>
  <section><title><p>第一章 出发</p></title><p>清晨出发，带上干粮与地图。</p></section>
</section>
<section><title><p>第二部 归来</p></title><p>故事在这里结束。</p></section>
</body>
</FictionBook>"#;
    fs::write(&path, xml).unwrap();
    let p = parser::parse_file(&path).unwrap();
    assert_eq!(p.format, "fb2");
    assert!(!p.plain);
    assert_eq!(p.sections.len(), 3);
    assert_eq!(p.sections[0].title, "第一部 启程");
    assert!(p.sections[0].content.contains("第一部的内容"));
    assert_eq!(p.sections[1].title, "第一章 出发");
    assert_eq!(p.sections[1].level, 2);
    assert_eq!(p.sections[2].title, "第二部 归来");
}

#[test]
fn test_corrupt_pdf_returns_error_without_panicking() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("坏文件.pdf");
    fs::write(&path, b"not a real pdf file at all").unwrap();
    let r = parser::parse_file(&path);
    assert!(r.is_err());
}

#[test]
fn test_markdown_cleaning_and_atx_only() {
    let text = "# 第一章 列表与标记\n\n正文里有 **加粗** 和 `行内代码`。\n\n1. 列表第一项\n2. 列表第二项\n\n```rust\nlet x = 1;\n```\n";
    let p = parser::text::parse_markdown("测试", text);
    assert_eq!(p.sections.len(), 1, "列表项不应被当作章节标题");
    assert_eq!(p.sections[0].title, "第一章 列表与标记");
    let cleaned = parser::text::clean_markdown(&p.sections[0].content);
    assert!(!cleaned.contains("**"));
    assert!(!cleaned.contains('`'));
    assert!(cleaned.contains("加粗"));
    assert!(cleaned.contains("let x = 1;"));

    // 导入后存库内容应为清理后的文本，而知识点仍能从原始标记中抽取
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("文档.md"), text).unwrap();
    let conn = db::open_in_memory().unwrap();
    let report = library::import_paths(&conn, &[dir.path().to_string_lossy().to_string()]);
    assert_eq!(report.imported.len(), 1);
    let trees = library::get_trees(&conn).unwrap();
    let ch = trees[0].chapters[0].id;
    let detail = library::get_chapter_detail(&conn, ch).unwrap();
    assert!(!detail.content.contains("**"));
    let kps = knowledge::list_kps(&conn, Some("加粗")).unwrap();
    assert!(kps.iter().any(|k| k.normalized == "加粗"), "加粗应被自动识别为知识点");
}

#[test]
fn test_import_resilience_with_broken_pdf() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("损坏.pdf"), b"%PDF-1.4 broken content").unwrap();
    fs::write(dir.path().join("正常.md"), "# 第一章 正常\n\n这是可以导入的正文。\n").unwrap();
    let conn = db::open_in_memory().unwrap();
    let report = library::import_paths(&conn, &[dir.path().to_string_lossy().to_string()]);
    assert_eq!(report.imported.len(), 1, "正常文档应成功导入");
    assert_eq!(report.errors.len(), 1, "损坏的 PDF 应记录为错误而不是中断整批");
}

#[test]
fn test_delete_document_keeps_annotations() {
    let dir = setup_sample_dir();
    let conn = db::open_in_memory().unwrap();
    library::import_paths(&conn, &[dir.path().to_string_lossy().to_string()]);
    let trees = library::get_trees(&conn).unwrap();
    let tree_a = trees.iter().find(|t| t.document.title == "所有权").unwrap();
    let tree_b = trees.iter().find(|t| t.document.title == "进阶").unwrap();
    let chapter_a = tree_a.chapters[0].children[0].children[0].id;
    let chapter_b = tree_b.chapters[0].children[0].children[0].id;
    let kp = knowledge::list_kps(&conn, Some("所有权")).unwrap().into_iter().find(|k| k.normalized == "所有权").unwrap();
    knowledge::add_annotation(&conn, kp.id, "explain", "删除文档后仍保留", "global", Some(chapter_a)).unwrap();

    let doc_a_id = tree_a.document.id;
    library::delete_document(&conn, doc_a_id).unwrap();
    let trees2 = library::get_trees(&conn).unwrap();
    assert_eq!(trees2.len(), 2);
    assert!(trees2.iter().all(|t| t.document.id != doc_a_id));
    let card = knowledge::get_kp_card(&conn, kp.id, chapter_b).unwrap();
    assert!(card.annotations.iter().any(|a| a.body.contains("删除文档后仍保留")));
    assert!(card.related_chapters.iter().all(|c| c.chapter_id != chapter_a));
}

#[test]
fn test_merge_last_chapter_errors_and_understood_toggle() {
    let dir = setup_sample_dir();
    let conn = db::open_in_memory().unwrap();
    library::import_paths(&conn, &[dir.path().to_string_lossy().to_string()]);
    let trees = library::get_trees(&conn).unwrap();
    let tree = trees.iter().find(|t| t.document.title == "并发").unwrap();
    let last_id = tree.chapters.last().unwrap().id;
    assert!(library::merge_with_next(&conn, last_id).is_err());

    let kp = knowledge::list_kps(&conn, Some("所有权")).unwrap().into_iter().next().unwrap();
    let updated = knowledge::set_kp_understood(&conn, kp.id, true).unwrap();
    assert!(updated.understood);
    let kp2 = knowledge::list_kps(&conn, Some("所有权")).unwrap().into_iter().next().unwrap();
    assert!(kp2.understood);
}

#[test]
fn test_scoped_annotations_and_generic_video_link() {
    let dir = setup_sample_dir();
    let conn = db::open_in_memory().unwrap();
    library::import_paths(&conn, &[dir.path().to_string_lossy().to_string()]);
    let trees = library::get_trees(&conn).unwrap();
    let tree = trees.iter().find(|t| t.document.title == "所有权").unwrap();
    let chapter_a = tree.chapters[0].children[0].children[0].id;
    let client = videos::http_client();
    let cand = videos::resolve_video_input(&client, "https://example.com/lecture/1").unwrap();
    assert_eq!(cand.platform, "link");
    let bound = videos::bind_video(&conn, chapter_a, &cand).unwrap();
    assert_eq!(bound.state, "bound");
    videos::bind_video(&conn, chapter_a, &cand).unwrap();
    assert_eq!(videos::list_chapter_videos(&conn, chapter_a).unwrap().len(), 1);

    let kp = knowledge::list_kps(&conn, Some("所有权")).unwrap().into_iter().find(|k| k.normalized == "所有权").unwrap();
    knowledge::add_annotation(&conn, kp.id, "explain", "仅本章可见", "chapter", Some(chapter_a)).unwrap();
    let other_chapter = tree.chapters[0].children[0].children[0].children[0].id;
    let card_other = knowledge::get_kp_card(&conn, kp.id, other_chapter).unwrap();
    assert!(!card_other.annotations.iter().any(|a| a.body.contains("仅本章可见")));
    let card_self = knowledge::get_kp_card(&conn, kp.id, chapter_a).unwrap();
    assert!(card_self.annotations.iter().any(|a| a.body.contains("仅本章可见")));
}

#[test]
fn test_search_special_characters() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("特殊.md"), "# 特殊字符\n\n进度 100% 完成，变量名 snake_case 也在正文里。\n").unwrap();
    let conn = db::open_in_memory().unwrap();
    library::import_paths(&conn, &[dir.path().to_string_lossy().to_string()]);
    let hits = chapterly_lib::search::search_chapters(&conn, "100%", 10).unwrap();
    assert_eq!(hits.len(), 1);
    assert!(hits[0].snippet.contains("100%"));
    let hits2 = chapterly_lib::search::search_chapters(&conn, "snake_case", 10).unwrap();
    assert_eq!(hits2.len(), 1);
    assert_eq!(chapterly_lib::search::search_chapters(&conn, "%", 10).unwrap().len(), 1);
}


#[test]
fn test_english_document_does_not_flood_candidates() {
    let content = "The Complete Guide to Mastering Claude Code. Automation & Advanced Prompting for Everyone.";
    let cands = knowledge::extract_candidates(content);
    let terms: Vec<String> = cands.iter().map(|(t, _)| t.to_lowercase()).collect();
    assert!(!terms.contains(&"the".to_string()), "纯英文正文不应把普通首字母大写单词当知识点");
    assert!(!terms.contains(&"complete".to_string()));
    assert!(!terms.contains(&"prompting".to_string()));
}


#[test]
fn test_chapter_kp_listing_is_scoped_to_chapter() {
    let dir = setup_sample_dir();
    let conn = db::open_in_memory().unwrap();
    library::import_paths(&conn, &[dir.path().to_string_lossy().to_string()]);
    let trees = library::get_trees(&conn).unwrap();
    let tree_own = trees.iter().find(|t| t.document.title == "所有权").unwrap();
    let tree_conc = trees.iter().find(|t| t.document.title == "并发").unwrap();
    let ch_own = tree_own.chapters[0].children[0].children[0].id;
    let ch_conc = tree_conc.chapters[0].id;

    let all = knowledge::list_kps(&conn, None).unwrap();
    let own = knowledge::list_chapter_kps(&conn, ch_own, None).unwrap();
    let conc = knowledge::list_chapter_kps(&conn, ch_conc, None).unwrap();

    assert!(own.iter().any(|k| k.normalized == "所有权"), "本章知识点应包含正文里出现过的词");
    assert!(!conc.iter().any(|k| k.normalized == "所有权"), "其他章节的知识点不应出现在本章列表中");
    assert!(own.len() < all.len(), "章节范围应比全局范围小");
    assert!(conc.iter().all(|k| all.iter().any(|a| a.id == k.id)));

    let filtered = knowledge::list_chapter_kps(&conn, ch_own, Some("所有权")).unwrap();
    assert!(filtered.iter().any(|k| k.normalized == "所有权"));
    assert!(knowledge::list_chapter_kps(&conn, ch_own, Some("绝不存在xyz")).unwrap().is_empty());
}


#[test]
fn test_batch_delete_documents() {
    let dir = setup_sample_dir();
    let conn = db::open_in_memory().unwrap();
    library::import_paths(&conn, &[dir.path().to_string_lossy().to_string()]);
    let trees = library::get_trees(&conn).unwrap();
    assert_eq!(trees.len(), 3);
    let ids: Vec<i64> = trees.iter().take(2).map(|t| t.document.id).collect();
    let removed = library::delete_documents(&conn, &ids).unwrap();
    assert_eq!(removed, 2);
    let left = library::get_trees(&conn).unwrap();
    assert_eq!(left.len(), 1);
    assert!(left.iter().all(|t| !ids.contains(&t.document.id)));
    // 不存在的 id 不报错，空列表直接返回 0
    assert_eq!(library::delete_documents(&conn, &[999999]).unwrap(), 0);
    assert_eq!(library::delete_documents(&conn, &[]).unwrap(), 0);
}
