//! audio2md-html - dung audio2md.html (tab = chu de, subtab = bai viet) cho repo audio2md (13/12/2026).
//!
//! Tach tu journal-html (resources/journal-html/rust, giu nguyen lam ban tham chieu). Khac:
//!   - Mau trang doc tu resources/journal-html/assets/{template,mobile-kit}.html (tuong doi voi --root),
//!     khong con phu thuoc .claude/skills.
//!   - Lenh moi `build`/`check` dung audio2md.html (module audio2md.rs); lenh journal cu chuyen sang `journal ...`.
//!   - Noi dung md cua bai (Gemini, transcript) khong chay directive @@ (Ctx.directives = false); link inline
//!     khong nhan dau nhay kep/khoang trang trong URL (chan chen thuoc tinh).
//!   - md(): them `# ` (h3), `---` (hr), gach dau dong `* `/`+ ` va dong thut le (muc con).
//!
//! Lenh (chay tu goc repo):
//!   audio2md-html build [--root <repo>] [--out audio2md.html] [--strict]
//!   audio2md-html check [--root <repo>]          kiem, khong ghi file
//!   audio2md-html journal build|check|init|add ...  (lenh cua journal-html, giu de doi chung)
use regex::Regex;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::OnceLock;

mod audio2md;

const MARK: &str = "Gdrive-ClaudeWork-link.md"; // file chi co o goc WorkDir (nhu gdpath)

// ---------------------------------------------------------------- tien ich chuoi
fn esc(s: &str) -> String {
    // html.escape(quote=False)
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

fn re(p: &'static str, cell: &'static OnceLock<Regex>) -> &'static Regex {
    cell.get_or_init(|| Regex::new(p).unwrap())
}

/// Inline markdown rut gon. Cong thuc LaTeX `$...$` (MathJax, D16 du an 58, 03/11/2026) giu nguyen (chi escape HTML, khong qua
/// cac regex markdown); the `<sub>`, `<sup>`, `<br>` viet tay duoc giu (ky hieu chi so duoi trong cau).
fn inline(s: &str) -> String {
    static C: OnceLock<Regex> = OnceLock::new();
    static B: OnceLock<Regex> = OnceLock::new();
    static P: OnceLock<Regex> = OnceLock::new();
    static A: OnceLock<Regex> = OnceLock::new();
    static K: OnceLock<Regex> = OnceLock::new();
    static M: OnceLock<Regex> = OnceLock::new();
    // tach cong thuc $...$ (khong qua dong, khong rong) thanh cho giu
    let mut math: Vec<String> = Vec::new();
    let s = re(r"\$([^$\n]+?)\$", &M).replace_all(s, |c: &regex::Captures| {
        math.push(format!("${}$", esc(&c[1])));
        format!("\u{1}{}\u{2}", math.len() - 1)
    });
    let s = esc(&s);
    let s = s.replace("&lt;sub&gt;", "<sub>").replace("&lt;/sub&gt;", "</sub>").replace("&lt;sup&gt;", "<sup>").replace("&lt;/sup&gt;", "</sup>").replace("&lt;br&gt;", "<br>");
    let s = re(r"`([^`]+)`", &C).replace_all(&s, "<code>${1}</code>");
    let s = re(r"\*\*([^*]+)\*\*", &B).replace_all(&s, "<b>${1}</b>");
    let s = re(r"\[\[(ok|warn|bad|info)\|([^\]]+)\]\]", &P).replace_all(&s, r#"<span class="pill ${1}">${2}</span>"#);
    let s = re(r#"\[([^\]]+)\]\((https?://[^)"\s]+|#[^)"\s]+)\)"#, &A).replace_all(&s, r#"<a href="${2}">${1}</a>"#);
    let s = re(r"\{cam:([^}]+)\}", &K).replace_all(&s, r#"<span class="cam">${1}</span>"#);
    let mut s = s.into_owned();
    for (i, m) in math.iter().enumerate() {
        s = s.replace(&format!("\u{1}{i}\u{2}"), m);
    }
    s
}

/// Tach o bang Markdown; '|' trong `code` hoac viet '\|' khong tach cot.
fn split_row(line: &str) -> Vec<String> {
    let mut s: &str = line.trim();
    if let Some(x) = s.strip_prefix('|') {
        s = x;
    }
    if s.ends_with('|') && !s.ends_with("\\|") {
        s = &s[..s.len() - 1];
    }
    let ch: Vec<char> = s.chars().collect();
    let (mut cells, mut buf, mut code, mut i) = (Vec::new(), String::new(), false, 0);
    while i < ch.len() {
        let c = ch[i];
        if c == '\\' && i + 1 < ch.len() && ch[i + 1] == '|' {
            buf.push('|');
            i += 2;
            continue;
        }
        if c == '`' {
            code = !code;
        }
        if c == '|' && !code {
            cells.push(buf.trim().to_string());
            buf.clear();
        } else {
            buf.push(c);
        }
        i += 1;
    }
    cells.push(buf.trim().to_string());
    cells
}

/// Gia tri JSON -> chuoi kieu Python str() (thieu khoa -> "").
fn vs(v: Option<&Value>) -> String {
    match v {
        None => String::new(),
        Some(Value::Null) => "None".into(),
        Some(Value::String(s)) => s.clone(),
        Some(Value::Bool(b)) => if *b { "True".into() } else { "False".into() },
        Some(x) => x.to_string(),
    }
}

fn truthy(v: Option<&Value>) -> bool {
    match v {
        None | Some(Value::Null) => false,
        Some(Value::String(s)) => !s.is_empty(),
        Some(Value::Bool(b)) => *b,
        Some(Value::Array(a)) => !a.is_empty(),
        Some(Value::Number(n)) => n.as_f64() != Some(0.0),
        Some(Value::Object(o)) => !o.is_empty(),
    }
}

fn arr<'a>(j: &'a Value, k: &str) -> &'a [Value] {
    j.get(k).and_then(|v| v.as_array()).map(|v| v.as_slice()).unwrap_or(&[])
}

enum Cell {
    T(String),
    Raw(String),
}

fn pill(kind: &str, text: &str) -> Cell {
    Cell::Raw(format!(r#"<span class="pill {}">{}</span>"#, kind, esc(text)))
}

fn table(head: &[&str], rows: Vec<Vec<Cell>>) -> String {
    let h: String = head.iter().map(|c| format!("<th>{}</th>", esc(c))).collect();
    let b: String = rows
        .iter()
        .map(|r| {
            let tds: String = r
                .iter()
                .map(|c| match c {
                    Cell::T(s) => format!("<td>{}</td>", inline(s)),
                    Cell::Raw(s) => format!("<td>{}</td>", s),
                })
                .collect();
            format!("<tr>{}</tr>", tds)
        })
        .collect();
    format!(r#"<div class="tbl"><table><thead><tr>{}</tr></thead><tbody>{}</tbody></table></div>"#, h, b)
}

fn lst(items: &[Value]) -> String {
    if items.is_empty() {
        return String::new();
    }
    let li: String = items.iter().map(|x| format!("<li>{}</li>", inline(&vs(Some(x))))).collect();
    format!(r#"<ul class="plain">{}</ul>"#, li)
}

/// Nhan trang thai task: truong "label" neu co (vd "xong đợt 1"), khong thi theo status.
fn task_label(x: &Value) -> String {
    match x.get("label").and_then(|v| v.as_str()) {
        Some(l) if !l.is_empty() => l.to_string(),
        _ => status_label(&vs(x.get("status"))).to_string(),
    }
}

fn status_label(s: &str) -> &'static str {
    match s {
        "ok" => "xong",
        "warn" => "đang làm",
        "bad" => "chặn",
        _ => "chờ",
    }
}

// ---------------------------------------------------------------- directive journal
fn d_journal(j: &Value, kind: &str) -> Result<String, String> {
    let t = |x: &Value, k: &str| Cell::T(vs(x.get(k)));
    Ok(match kind {
        "D" => table(
            &["Mã", "Quyết định", "Lý do", "Ảnh hưởng", "Task", "Ngày"],
            arr(j, "D").iter().map(|d| vec![t(d, "id"), t(d, "what"), t(d, "why"), t(d, "impact"), t(d, "task"), t(d, "date")]).collect(),
        ),
        "C" => {
            if arr(j, "C").is_empty() {
                r#"<p class="mut">Chưa có thay đổi so với spec.</p>"#.to_string()
            } else {
                // cot Task khi co muc ghi task (201); cot Ngay khi co date hoac khong co task (53, giu doi chung 1:1)
                let has_task = arr(j, "C").iter().any(|c| c.get("task").is_some());
                let has_date = arr(j, "C").iter().any(|c| c.get("date").is_some()) || !has_task;
                let mut head = vec!["Mã", "Spec / hiện trạng nói gì", "Đã đổi thành", "Vì sao"];
                if has_task { head.push("Task"); }
                if has_date { head.push("Ngày"); }
                table(&head, arr(j, "C").iter().map(|c| {
                    let mut r = vec![t(c, "id"), t(c, "spec"), t(c, "changed"), t(c, "why")];
                    if has_task { r.push(t(c, "task")); }
                    if has_date { r.push(t(c, "date")); }
                    r
                }).collect())
            }
        }
        "E" => {
            let cards: String = arr(j, "E")
                .iter()
                .map(|e| {
                    format!(
                        r#"<article class="card"><h3>{} - {}</h3><p><b>Chọn:</b> {}<br><b>Bỏ:</b> {}<br><b>Vì:</b> {}<br><b>Giá phải trả:</b> {}</p></article>"#,
                        esc(&vs(e.get("id"))),
                        inline(&vs(e.get("title"))),
                        inline(&vs(e.get("chosen"))),
                        inline(&vs(e.get("dropped"))),
                        inline(&vs(e.get("why"))),
                        inline(&vs(e.get("cost")))
                    )
                })
                .collect();
            format!(r#"<div class="cards">{}</div>"#, cards)
        }
        "V" => table(
            &["Mã", "Vấn đề", "Xử lý tạm", "Cần gì để đóng", "Trạng thái"],
            arr(j, "V")
                .iter()
                .map(|v| {
                    let closed = vs(v.get("status")) == "closed";
                    vec![t(v, "id"), t(v, "issue"), t(v, "handling"), t(v, "need"), pill(if closed { "ok" } else { "warn" }, if closed { "đã đóng" } else { "mở" })]
                })
                .collect(),
        ),
        "Q" => table(
            &["Mã", "Câu hỏi", "Khuyến nghị", "Sếp chốt", "Ngày"],
            arr(j, "Q")
                .iter()
                .map(|q| {
                    let ans = if truthy(q.get("answer")) { vs(q.get("answer")) } else { "{cam:chờ sếp}".into() };
                    vec![t(q, "id"), t(q, "question"), t(q, "recommend"), Cell::T(ans), t(q, "date")]
                })
                .collect(),
        ),
        "tasks" => {
            // cot mac dinh nhu 53; journal.task_cols = [["Tieu de", "truong"], ...] de doi (201: Sản phẩm, Liên quan)
            let cols: Vec<(String, String)> = match j.get("task_cols").and_then(|v| v.as_array()) {
                Some(a) => a.iter().map(|c| (vs(c.get(0)), vs(c.get(1)))).collect(),
                None => [("Task", "code"), ("Nội dung", "title"), ("Trạng thái", "status"), ("Ghi chú", "note")].iter().map(|(a, b)| (a.to_string(), b.to_string())).collect(),
            };
            let head: Vec<&str> = cols.iter().map(|c| c.0.as_str()).collect();
            table(&head, arr(j, "tasks").iter().map(|x| cols.iter().map(|(_, f)| match f.as_str() {
                "code" => Cell::T(format!("[{}](#{})", vs(x.get("code")), vs(x.get("id")))),
                "status" => { let st = vs(x.get("status")); pill(&st, &task_label(x)) }
                k => t(x, k),
            }).collect()).collect())
        }
        "log" => {
            let li: String = arr(j, "log")
                .iter()
                .map(|l| format!("<li><time>{} - {}</time>{}</li>", esc(&vs(l.get("date"))), esc(&vs(l.get("title"))), lst(arr(l, "items"))))
                .collect();
            format!(r#"<ol class="log">{}</ol>"#, li)
        }
        "need" => arr(j, "need_know")
            .iter()
            .map(|n| {
                // need_know.kind (tuy chon): "info", "warn" -> class "callout info"
                let cls = match n.get("kind").and_then(|v| v.as_str()) {
                    Some(k) if !k.is_empty() => format!("callout {k}"),
                    _ => "callout".into(),
                };
                format!(r#"<div class="{cls}"><b>{}:</b> {}</div>"#, inline(&vs(n.get("title"))), inline(&vs(n.get("text"))))
            })
            .collect(),
        k => return Err(format!("@@journal {k}: khong co (D, C, E, V, Q, tasks, log, need)")),
    })
}

// ---------------------------------------------------------------- markdown rut gon
struct Ctx<'a> {
    root: &'a Path,
    journal: &'a Value,
    warn: Vec<String>,
    /// false: dong `@@` la van ban thuong (noi dung md cua bai audio2md, khong tin cay)
    directives: bool,
}

fn directive(ctx: &mut Ctx, line: &str) -> String {
    let parts: Vec<&str> = line[2..].split_whitespace().collect();
    if parts.is_empty() {
        return String::new();
    }
    let (name, args) = (parts[0], &parts[1..]);
    let r = match name {
        "journal" => d_journal(ctx.journal, args.first().copied().unwrap_or("")),
        "include" => match args.first() {
            Some(p) => read_text(&ctx.root.join(p)).map_err(|e| format!("@@include {p}: {e}")),
            None => Err("@@include thieu duong dan".into()),
        },
        // @@doan-giua <phan> (23/11/2026): manh dung chung cua skill science-middle (khoa hoc doan giua),
        // doc tu <WorkDir>/.claude/skills/science-middle/assets/html/<phan>.html (sinh bang `doan-giua dung`).
        "doan-giua" => match args.first() {
            Some(p) => workdir(ctx.root)
                .and_then(|wd| read_text(&wd.join(".claude/skills/science-middle/assets/html").join(format!("{p}.html"))))
                .map_err(|e| format!("@@doan-giua {p}: {e} (chay doan-giua dung)")),
            None => Err("@@doan-giua thieu phan (tong-quan, so-do, co-so, ap-dung)".into()),
        },
        _ => {
            let f = if args.is_empty() { format!("{name}.html") } else { format!("{name}-{}.html", args.join("-")) };
            let p = ctx.root.join("data/html/fragments").join(&f);
            read_text(&p).map_err(|_| format!("thieu manh data/html/fragments/{f} (directive @@{name})"))
        }
    };
    match r {
        Ok(s) => s,
        Err(e) => {
            ctx.warn.push(e.clone());
            format!(r#"<div class="callout">{}</div>"#, esc(&e))
        }
    }
}

fn md(text: &str, ctx: &mut Ctx) -> String {
    static NUM: OnceLock<Regex> = OnceLock::new();
    static SEP: OnceLock<Regex> = OnceLock::new();
    static OL: OnceLock<Regex> = OnceLock::new();
    let num = re(r"^[-+]?[\d.,]+ ?%?$", &NUM);
    let sep = re(r"^:?-+:?$", &SEP);
    let ol = re(r"^\s*\d+\. ", &OL);
    static UL: OnceLock<Regex> = OnceLock::new();
    let ul = re(r"^\s*[-*+] ", &UL);
    let lines: Vec<&str> = text.split('\n').collect();
    let (mut out, mut para, mut i): (Vec<String>, Vec<String>, usize) = (Vec::new(), Vec::new(), 0);
    let flush = |para: &mut Vec<String>, out: &mut Vec<String>| {
        if !para.is_empty() {
            out.push(format!("<p>{}</p>", inline(&para.join(" "))));
            para.clear();
        }
    };
    while i < lines.len() {
        let ln = lines[i].trim_end();
        if ln.trim().is_empty() {
            flush(&mut para, &mut out);
            i += 1;
            continue;
        }
        if ctx.directives && ln.starts_with("@@") {
            flush(&mut para, &mut out);
            out.push(directive(ctx, ln));
            i += 1;
            continue;
        }
        if ln.starts_with("```") {
            flush(&mut para, &mut out);
            let mut buf = Vec::new();
            i += 1;
            while i < lines.len() && !lines[i].starts_with("```") {
                buf.push(lines[i]);
                i += 1;
            }
            out.push(format!("<pre><code>{}</code></pre>", esc(&buf.join("\n"))));
            i += 1;
            continue;
        }
        if ln.trim() == "---" || ln.trim() == "***" {
            flush(&mut para, &mut out);
            out.push("<hr>".into());
            i += 1;
            continue;
        }
        let heads = [("#### ", "h4"), ("### ", "h4"), ("## ", "h3"), ("# ", "h3")];
        if let Some((p, tag)) = heads.iter().find(|(p, _)| ln.starts_with(p)) {
            flush(&mut para, &mut out);
            // "## Tieu de {#id}" -> <h3 id="id"> (muc luc nhanh, link #id; skill implementation - 05/11/2026)
            let txt = &ln[p.len()..];
            match txt.trim_end().strip_suffix('}').and_then(|t| t.rsplit_once(" {#")) {
                Some((t, id)) if !id.is_empty() && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') => {
                    out.push(format!("<{tag} id=\"{id}\">{}</{tag}>", inline(t)))
                }
                _ => out.push(format!("<{tag}>{}</{tag}>", inline(txt))),
            }
            i += 1;
            continue;
        }
        if let Some(x) = ln.strip_prefix(">! ") {
            flush(&mut para, &mut out);
            out.push(format!(r#"<div class="callout info">{}</div>"#, inline(x)));
            i += 1;
            continue;
        }
        if let Some(x) = ln.strip_prefix("> ") {
            flush(&mut para, &mut out);
            out.push(format!(r#"<div class="callout">{}</div>"#, inline(x)));
            i += 1;
            continue;
        }
        if ln.starts_with('|') {
            flush(&mut para, &mut out);
            let mut rows = Vec::new();
            while i < lines.len() && lines[i].starts_with('|') {
                rows.push(split_row(lines[i]));
                i += 1;
            }
            let head = rows[0].clone();
            let body: Vec<Vec<String>> = rows[1..].iter().filter(|r| !r.iter().all(|c| sep.is_match(c))).cloned().collect();
            let cell = |r: &Vec<String>, j: usize| r.get(j).cloned().unwrap_or_default();
            let numcols: Vec<usize> = (0..head.len())
                .filter(|&j| !body.is_empty() && body.iter().all(|r| { let c = cell(r, j); num.is_match(&c) || c.is_empty() }))
                .collect();
            let h: String = head.iter().map(|c| format!("<th>{}</th>", inline(c))).collect();
            let b: String = body
                .iter()
                .map(|r| {
                    let tds: String = (0..head.len())
                        .map(|j| format!("{}{}</td>", if numcols.contains(&j) { r#"<td class="num">"# } else { "<td>" }, inline(&cell(r, j))))
                        .collect();
                    format!("<tr>{tds}</tr>")
                })
                .collect();
            out.push(format!(r#"<div class="tbl"><table><thead><tr>{h}</tr></thead><tbody>{b}</tbody></table></div>"#));
            continue;
        }
        if ul.is_match(ln) {
            flush(&mut para, &mut out);
            let mut items = Vec::new();
            while i < lines.len() && ul.is_match(lines[i].trim_end()) {
                let l = lines[i].trim_end();
                let sub = l.starts_with(' ') || l.starts_with('\t');
                let txt = ul.replace(l, "");
                items.push(if sub { format!("<li class=\"sub\">{}</li>", inline(&txt)) } else { format!("<li>{}</li>", inline(&txt)) });
                i += 1;
            }
            out.push(format!(r#"<ul class="plain">{}</ul>"#, items.concat()));
            continue;
        }
        if ol.is_match(ln) {
            flush(&mut para, &mut out);
            let mut items = Vec::new();
            while i < lines.len() && ol.is_match(lines[i]) {
                items.push(format!("<li>{}</li>", inline(&ol.replace(lines[i], ""))));
                i += 1;
            }
            out.push(format!(r#"<ol class="steps">{}</ol>"#, items.concat()));
            continue;
        }
        para.push(ln.to_string());
        i += 1;
    }
    flush(&mut para, &mut out);
    out.join("\n")
}

// ---------------------------------------------------------------- doc, ghi, vung tay, kit
fn read_text(p: &Path) -> Result<String, String> {
    fs::read_to_string(p).map(|s| s.replace("\r\n", "\n")).map_err(|e| format!("{}: {e}", p.display()))
}

/// Mau trang + kit di dong cua repo (resources/journal-html/assets, chep tu skill - xem NGUON.md).
fn assets(root: &Path) -> Result<(String, String), String> {
    let a = root.join("resources/journal-html/assets");
    Ok((read_text(&a.join("template.html"))?, read_text(&a.join("mobile-kit.html"))?))
}

fn read_json(p: &Path) -> Result<Value, String> {
    serde_json::from_str(&read_text(p)?).map_err(|e| format!("{}: JSON loi {e}", p.display()))
}

fn workdir(from: &Path) -> Result<PathBuf, String> {
    let abs = fs::canonicalize(from).map_err(|e| format!("{}: {e}", from.display()))?;
    abs.ancestors().find(|p| p.join(MARK).exists()).map(|p| p.to_path_buf()).ok_or_else(|| format!("khong tim thay WorkDir (file {MARK}) phia tren {}", from.display()))
}

/// Giu vung <!-- TAY:id:BEGIN --> ... <!-- TAY:id:END --> cua file cu.
fn restore_manual(old: &str, mut new: String) -> String {
    static B: OnceLock<Regex> = OnceLock::new();
    for m in re(r"<!-- TAY:([\w-]+):BEGIN -->", &B).captures_iter(old) {
        let id = &m[1];
        let (bg, en) = (format!("<!-- TAY:{id}:BEGIN -->"), format!("<!-- TAY:{id}:END -->"));
        let s0 = m.get(0).unwrap().start();
        let Some(e0) = old[s0..].find(&en).map(|k| s0 + k + en.len()) else { continue };
        if let Some(s1) = new.find(&bg) {
            if let Some(e1) = new[s1..].find(&en).map(|k| s1 + k + en.len()) {
                new.replace_range(s1..e1, &old[s0..e0]);
            }
        }
    }
    new
}

fn inject_kit(html: &str, kit: &str) -> String {
    static K: OnceLock<Regex> = OnceLock::new();
    let block = format!("{}\n", kit.trim());
    let bre = re(r"(?s)<!-- MOBILE-KIT:BEGIN.*?<!-- MOBILE-KIT:END -->(?:\r?\n)?", &K);
    if let Some(m) = bre.find(html) {
        let rep = if m.as_str().ends_with('\n') { block.as_str() } else { block.trim_end_matches(['\r', '\n']) };
        return format!("{}{}{}", &html[..m.start()], rep, &html[m.end()..]);
    }
    if let Some(i) = html.to_lowercase().rfind("</body>") {
        return format!("{}{}{}", &html[..i], block, &html[i..]);
    }
    format!("{}\n{}", html.trim_end_matches('\n'), block)
}

// ---------------------------------------------------------------- build
struct Built {
    page: String,
    out: PathBuf,
    warn: Vec<String>,
    summary: String,
    stats: Stats,
}

// ---------------------------------------------------------------- check --json (L0, DeepSeek pilot, 04/11/2026)
/// So canh bao toi da dua vao JSON; vuot thi cat va dat `truncated`.
const MAX_ERRORS: usize = 50;

/// So lieu tom tat cua mot lan dung trang, du cho ca dong `summary` (chuoi) va JSON.
struct Stats {
    out: String,
    bytes: usize,
    tabs: usize,
    panes: usize,
    counts: Vec<(&'static str, usize)>,
}

/// Goi y sua ngan gon theo noi dung canh bao; khong nhan ra thi tra chuoi rong.
fn fix_for(w: &str) -> String {
    if let Some(p) = w.strip_prefix("thieu data/html/sections/") {
        return format!("tạo data/html/sections/{p}");
    }
    if let Some(rest) = w.strip_prefix("thieu manh data/html/fragments/") {
        let name = rest.split(" (").next().unwrap_or(rest);
        let name = name.strip_suffix(".html").unwrap_or(name);
        return format!("tạo fragments/{name}.html");
    }
    // canh bao link neo khong co dich (link #id / href="#id")
    if (w.contains("link") || w.contains("href") || w.contains("neo")) && w.contains('#') {
        return "sửa href hoặc thêm id".to_string();
    }
    String::new()
}

/// Danh sach canh bao -> mang `errors` (toi da MAX_ERRORS) va co bi cat khong.
fn errors_json(warn: &[String]) -> (Vec<Value>, bool) {
    let truncated = warn.len() > MAX_ERRORS;
    let items = warn.iter().take(MAX_ERRORS).map(|w| json!({"what": w, "fix": fix_for(w)})).collect();
    (items, truncated)
}

/// Bao cao JSON cua `check --json`; thu tu khoa theo dac ta (serde_json preserve_order).
fn report_json(st: &Stats, warn: &[String]) -> Value {
    let (errors, truncated) = errors_json(warn);
    let mut counts = serde_json::Map::new();
    for (k, n) in &st.counts {
        counts.insert((*k).to_string(), json!(n));
    }
    json!({
        "ok": warn.is_empty(),
        "out": st.out,
        "bytes": st.bytes,
        "tabs": st.tabs,
        "panes": st.panes,
        "counts": counts,
        "errors": errors,
        "truncated": truncated,
    })
}

/// Thẻ số liệu có thể mang "tone": ok | warn | bad (màu số, CSS .stat.ok/.warn/.bad của template).
fn tone_cls(s: &Value) -> &'static str {
    match vs(s.get("tone")).as_str() {
        "ok" => "stat ok",
        "warn" => "stat warn",
        "bad" => "stat bad",
        _ => "stat",
    }
}

fn build(root: &Path) -> Result<Built, String> {
    let j = read_json(&root.join("data/journal.json"))?;
    let site = read_json(&root.join("data/html/site.json"))?;
    for k in ["title", "eyebrow", "hero_note", "updated", "session", "tasks", "D", "C", "E", "V", "Q", "log", "need_know"] {
        if j.get(k).is_none() {
            return Err(format!("data/journal.json thieu khoa '{k}'"));
        }
    }
    let out = root.join(site.get("out").and_then(|v| v.as_str()).ok_or("site.json thieu 'out'")?);
    let slug = site.get("slug").and_then(|v| v.as_str()).ok_or("site.json thieu 'slug'")?;
    let note = site.get("builder_note").and_then(|v| v.as_str()).unwrap_or("Dựng bằng <code>journal-html</code> từ <code>data/</code>.");
    let tabs = arr(&site, "tabs");
    if tabs.is_empty() {
        return Err("site.json thieu 'tabs'".into());
    }
    let (tpl, kit) = assets(root)?;
    let title = vs(j.get("title"));
    let mut head = format!("{}<body>\n", tpl.split("<body>").next().unwrap()).replace("__TITLE__", &esc(&title)).replace("__SLUG__", slug);
    // site.mathjax (tuy chon, D16 du an 58): MathJax 3 tu cdn.jsdelivr.net (CSP artifact cho phep) cho cong thuc $...$ va $$...$$;
    // bo qua code/pre de `$ok` trong Tcl khong bi hieu la cong thuc.
    if site.get("mathjax").and_then(|v| v.as_bool()).unwrap_or(false) {
        if let Some(k) = head.find("</head>") {
            head.insert_str(k, concat!(
                "<script>window.MathJax={tex:{inlineMath:[['$','$'],['\\\\(','\\\\)']],displayMath:[['$$','$$'],['\\\\[','\\\\]']]},",
                "options:{skipHtmlTags:['script','noscript','style','textarea','pre','code']}};</script>\n",
                "<script async src=\"https://cdn.jsdelivr.net/npm/mathjax@3/es5/tex-chtml.js\"></script>\n"));
        }
    }
    // site.head_extra (tuy chon): file HTML (thuong <style>) cua du an chen cuoi <head> - vd CSS cay thu muc .ftree (201)
    if let Some(p) = site.get("head_extra").and_then(|v| v.as_str()) {
        let extra = read_text(&root.join(p))?;
        if let Some(k) = head.find("</head>") {
            head.insert_str(k, &format!("{}\n", extra.trim_end()));
        }
    }
    let ti = tpl.find("<script>(function(){\nvar KEY=").ok_or("template.html: khong thay khoi script tab")?;
    let tail = tpl[ti..].replace("__SLUG__", slug);

    let tasks = arr(&j, "tasks");
    let status: HashMap<String, (String, String)> = tasks.iter().map(|t| (vs(t.get("id")), (vs(t.get("status")), task_label(t)))).collect();
    let n_done = tasks.iter().filter(|t| vs(t.get("status")) == "ok").count();
    let v_open = arr(&j, "V").iter().filter(|v| vs(v.get("status")) != "closed").count();
    let q_done = arr(&j, "Q").iter().filter(|q| truthy(q.get("answer"))).count();
    let mut stats = String::new();
    let default_stats = json!([{"kind": "tasks"}, {"kind": "D"}, {"kind": "C"}, {"kind": "V_open"}, {"kind": "Q_done"}]);
    let st_cfg = site.get("stats").unwrap_or(&default_stats);
    for s in st_cfg.as_array().map(|a| a.as_slice()).unwrap_or(&[]) {
        let (cls, b, span) = match vs(s.get("kind")).as_str() {
            "tasks" => ("stat", format!("{}/{}", n_done, tasks.len()), s.get("label").map(|l| vs(Some(l))).unwrap_or_else(|| "nhiệm vụ xong".into())),
            "D" => ("stat", arr(&j, "D").len().to_string(), s.get("label").map(|l| vs(Some(l))).unwrap_or_else(|| "quyết định D".into())),
            "C" => ("stat", arr(&j, "C").len().to_string(), "thay đổi C".into()),
            "E" => ("stat", arr(&j, "E").len().to_string(), "đánh đổi E".into()),
            "V_open" => (if v_open > 0 { "stat warn" } else { "stat " }, v_open.to_string(), "vấn đề V còn mở".into()),
            "Q_done" => ("stat", format!("{}/{}", q_done, arr(&j, "Q").len()), s.get("label").map(|l| vs(Some(l))).unwrap_or_else(|| "câu hỏi Q đã chốt".into())),
            "count_json" => {
                let p = vs(s.get("path"));
                let n = read_json(&root.join(&p)).ok().and_then(|v| v.as_array().map(|a| a.len())).unwrap_or(0);
                (tone_cls(s), n.to_string(), vs(s.get("label")))
            }
            "value" => (tone_cls(s), vs(s.get("value")), vs(s.get("label"))),
            k => return Err(format!("site.json stats: kind '{k}' khong co (tasks, D, C, V_open, Q_done, count_json, value)")),
        };
        stats.push_str(&format!(r#"<div class="{cls}"><b>{}</b><span>{}</span></div>"#, esc(&b), esc(&span)));
    }
    let mut b: Vec<String> = Vec::new();
    b.push(format!(
        r#"<div class="hero"><div class="in"><header class="top"><p class="eyebrow">{}</p><h1>{}</h1>{}<p class="small hero-note">{} Cập nhật: {} (phiên {}). {}</p></header><section class="stats">{}</section></div></div>"#,
        esc(&vs(j.get("eyebrow"))),
        esc(&title),
        j.get("lede").map(|l| format!(r#"<p class="lede">{}</p>"#, inline(&vs(Some(l))))).unwrap_or_default(),
        inline(&vs(j.get("hero_note"))),
        esc(&vs(j.get("updated"))),
        vs(j.get("session")),
        note,
        stats
    ));
    // tab: [{"id","label","subs":[[sid,label],...]}]
    let mut tab_list: Vec<(String, String, Vec<(String, String)>)> = Vec::new();
    for t in tabs {
        let subs: Vec<(String, String)> = arr(t, "subs").iter().map(|s| (vs(s.get(0)), vs(s.get(1)))).collect();
        if subs.is_empty() {
            return Err(format!("site.json tab '{}' khong co subs", vs(t.get("id"))));
        }
        tab_list.push((vs(t.get("id")), vs(t.get("label")), subs));
    }
    let mut nav = String::from(r#"<nav class="tabsbar" aria-label="Tab"><div class="in"><div class="tabs-g" role="tablist">"#);
    for (g, lab, subs) in &tab_list {
        nav.push_str(&format!(r##"<a href="#{}" role="tab" data-g="{}">{}</a>"##, subs[0].0, g, esc(lab)));
    }
    nav.push_str(r#"</div></div><div class="subbar"><div class="in">"#);
    for (g, _, subs) in &tab_list {
        nav.push_str(&format!(r#"<div class="tabs-s" data-g="{g}" role="tablist">"#));
        for (sid, sl) in subs {
            nav.push_str(&format!(r##"<a href="#{sid}" role="tab" data-t="{sid}">{}</a>"##, esc(sl)));
        }
        nav.push_str("</div>");
    }
    nav.push_str("</div></div></nav>");
    b.push(nav);
    b.push(r#"<main class="wrap">"#.into());
    let mut ctx = Ctx { root, journal: &j, warn: Vec::new(), directives: true };
    let sec = root.join("data/html/sections");
    for (_, _, subs) in &tab_list {
        for (sid, sl) in subs {
            let p = sec.join(format!("{sid}.md"));
            let text = if p.exists() {
                read_text(&p)?
            } else {
                ctx.warn.push(format!("thieu data/html/sections/{sid}.md"));
                format!("# {sl}\n\n(chưa có nội dung)")
            };
            let (first, body) = text.split_once('\n').unwrap_or((&text, ""));
            let t0 = first.trim_start_matches(['#', ' ']).trim();
            let title = if t0.is_empty() { sl.as_str() } else { t0 };
            let st = status.get(sid).map(|(s, l)| format!(r#" <span class="pill {}">{}</span>"#, s, esc(l))).unwrap_or_default();
            let html = md(body, &mut ctx);
            b.push(format!("<section class=\"pane\" id=\"{sid}\"><h2>{}{st}</h2>\n<!-- TAY:{sid}:BEGIN --><!-- TAY:{sid}:END -->\n{html}\n</section>", inline(title)));
        }
    }
    b.push("</main>".into());
    let mut page = format!("{}{}\n{}", head, b.join("\n"), tail);
    if out.exists() {
        page = restore_manual(&read_text(&out)?, page);
    }
    page = inject_kit(&page, &kit);
    let stats = Stats {
        out: out.file_name().unwrap().to_string_lossy().into_owned(),
        bytes: page.len(),
        tabs: tab_list.len(),
        panes: tab_list.iter().map(|t| t.2.len()).sum(),
        counts: vec![
            ("D", arr(&j, "D").len()),
            ("C", arr(&j, "C").len()),
            ("E", arr(&j, "E").len()),
            ("V", arr(&j, "V").len()),
            ("Q", arr(&j, "Q").len()),
        ],
    };
    let summary = format!(
        "{} {} bytes; tab {}; pane {}; D{} C{} V{} Q{}",
        stats.out,
        stats.bytes,
        stats.tabs,
        stats.panes,
        arr(&j, "D").len(),
        arr(&j, "C").len(),
        arr(&j, "V").len(),
        arr(&j, "Q").len()
    );
    Ok(Built { page, out, warn: ctx.warn, summary, stats })
}

// ---------------------------------------------------------------- init (mau new-project v2)
/// Bo tab mac dinh cua du an moi: 5 nhom, 10 pane theo skill implementation (Q-WS35c, 12/11/2026;
/// truoc do 4 nhom, 8 pane, thieu nhom Task va pane Huong dan).
const INIT_SECS: [(&str, &str); 10] = [
    ("tong-quan", "# Tổng quan\n\n@@journal tasks\n"),
    ("can-biet", "# Sếp cần biết\n\n@@journal need\n"),
    ("t1", "# T1 - (tên nhiệm vụ)

## Yêu cầu theo spec

(chưa có)

## Việc đã làm

(chưa có)

## Kết quả, kiểm tra

(chưa có)

## Liên quan

(mã D, C, V, Q)
"),
    ("quyet-dinh", "# Quyết định (D)\n\n@@journal D\n"),
    ("thay-doi", "# Thay đổi so với spec (C)\n\n@@journal C\n"),
    ("danh-doi", "# Đánh đổi\n\n@@journal E\n"),
    ("van-de", "# Vấn đề (V)\n\n@@journal V\n"),
    ("cau-hoi", "# Câu hỏi (Q)\n\n@@journal Q\n"),
    ("nhat-ky", "# Nhật ký phiên\n\n@@journal log\n"),
    ("huong-dan", "# Hướng dẫn

## Dựng lại trang

- Thêm mục: `journal-html add D --set what=\"...\" --set why=\"...\" --build` (D, C, E, V, Q, log, need, task; tự đánh mã); nội dung dài sửa `data/html/sections/<id>.md`; không sửa tay file HTML.
- Từ gốc dự án: `journal-html check` rồi `journal-html build --strict`.
- Thêm task: thêm dòng vào `tasks` của `data/journal.json`, tab con vào nhóm `task` của `data/html/site.json`, file `data/html/sections/t2.md`.

## Chuỗi chạy của dự án

(chưa có)
"),
];

fn init_data(title: &str, slug: &str, out: &str, today: &str) -> (Value, Value) {
    let j = json!({
        "title": title, "eyebrow": "Nhật ký triển khai", "hero_note": "Đặc tả: plan dự án.", "updated": today, "session": 1,
        "tasks": [{"id": "t1", "code": "T1", "title": "(tên nhiệm vụ)", "status": "info", "label": "chờ"}],
        "D": [], "C": [], "E": [], "V": [], "Q": [],
        "log": [{"date": today, "title": "Phiên 1 - lập trang", "items": ["Dựng journal bằng `journal-html init`."]}],
        "need_know": []
    });
    let site = json!({
        "out": out, "slug": slug,
        "builder_note": "Dựng bằng <code>journal-html</code> từ <code>data/</code>.",
        "stats": [{"kind": "tasks"}, {"kind": "D"}, {"kind": "C"}, {"kind": "V_open"}, {"kind": "Q_done"}],
        "tabs": [
            {"id": "tq", "label": "Tổng quan", "subs": [["tong-quan", "Tổng quan"], ["can-biet", "Sếp cần biết"]]},
            {"id": "task", "label": "Task", "subs": [["t1", "T1"]]},
            {"id": "qd", "label": "Quyết định, thay đổi", "subs": [["quyet-dinh", "Quyết định (D)"], ["thay-doi", "Thay đổi (C)"], ["danh-doi", "Đánh đổi"]]},
            {"id": "vd", "label": "Vấn đề, câu hỏi", "subs": [["van-de", "Vấn đề (V)"], ["cau-hoi", "Câu hỏi (Q)"]]},
            {"id": "nk", "label": "Nhật ký", "subs": [["nhat-ky", "Nhật ký phiên"], ["huong-dan", "Hướng dẫn"]]}
        ]
    });
    (j, site)
}

fn init(root: &Path, title: &str, slug: &str, out: &str) -> Result<(), String> {
    let (j, site) = init_data(title, slug, out, &today());
    let w = |p: PathBuf, s: String| -> Result<(), String> {
        if p.exists() {
            println!("giu (da co): {}", p.display());
            return Ok(());
        }
        fs::create_dir_all(p.parent().unwrap()).map_err(|e| e.to_string())?;
        fs::write(&p, s).map_err(|e| e.to_string())?;
        println!("tao: {}", p.display());
        Ok(())
    };
    w(root.join("data/journal.json"), serde_json::to_string_pretty(&j).unwrap() + "\n")?;
    w(root.join("data/html/site.json"), serde_json::to_string_pretty(&site).unwrap() + "\n")?;
    fs::create_dir_all(root.join("data/html/fragments")).map_err(|e| e.to_string())?;
    for (id, s) in INIT_SECS {
        w(root.join(format!("data/html/sections/{id}.md")), s.to_string())?;
    }
    Ok(())
}

// ---------------------------------------------------------------- add (O1, workspace-plan muc 6f, 12/11/2026)
/// Khoa mang trong journal.json theo loai lenh add.
fn add_key(kind: &str) -> Option<&'static str> {
    Some(match kind {
        "D" => "D",
        "C" => "C",
        "E" => "E",
        "V" => "V",
        "Q" => "Q",
        "log" => "log",
        "need" => "need_know",
        "task" => "tasks",
        _ => return None,
    })
}

/// So o duoi cua ma ("D07" -> 7, "T3b" -> 3); khong co so thi None.
fn code_num(s: &str, prefix: &str) -> Option<u64> {
    let rest = s.strip_prefix(prefix).or_else(|| s.strip_prefix(&prefix.to_lowercase()))?;
    let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
    digits.parse().ok()
}

/// Truong chua ma cua muc: "id" neu muc co id dang chu, khong thi "code" (vd 521_Rust_FreeCad).
fn code_field(items: &[Value]) -> &'static str {
    let with_id = items.iter().filter(|x| x.get("id").map(|v| v.is_string()).unwrap_or(false)).count();
    let with_code = items.iter().filter(|x| x.get("code").map(|v| v.is_string()).unwrap_or(false)).count();
    if with_code > with_id { "code" } else { "id" }
}

/// Ngay dd/mm/yyyy o dau chuoi -> so so sanh duoc (yyyymmdd).
fn date_key(s: &str) -> Option<u32> {
    let p: Vec<&str> = s.get(..10)?.split('/').collect();
    if p.len() != 3 {
        return None;
    }
    Some(p[2].parse::<u32>().ok()? * 10000 + p[1].parse::<u32>().ok()? * 100 + p[0].parse::<u32>().ok()?)
}

/// Chen dau mang (moi nhat tren cung) hay cuoi mang: theo chieu dang dung cua chinh journal;
/// mang rong hoac 1 muc thi theo quy uoc skill implementation (D, C, E, V, log, need tren cung; Q, task cuoi).
fn add_at_front(kind: &str, items: &[Value], field: &str) -> bool {
    let default = !matches!(kind, "Q" | "task");
    if items.len() < 2 || kind == "need" || kind == "task" {
        return default;
    }
    let (a, b) = (&items[0], &items[items.len() - 1]);
    let order = if kind == "log" {
        date_key(&vs(a.get("date"))).zip(date_key(&vs(b.get("date"))))
    } else {
        code_num(&vs(a.get(field)), kind).map(|x| x as u32).zip(code_num(&vs(b.get(field)), kind).map(|x| x as u32))
    };
    match order {
        Some((x, y)) if x > y => true,
        Some((x, y)) if x < y => false,
        _ => default,
    }
}

/// Ma ke tiep: lon nhat + 1, giu do rong (toi thieu 2 chu so cho D/C/E/V/Q, task "T<n>" khong dem 0).
fn next_code(kind: &str, items: &[Value], field: &str) -> String {
    let prefix = if kind == "task" { "T" } else { kind };
    let mut max = 0u64;
    let mut width = if kind == "task" { 1 } else { 2 };
    for x in items {
        let s = vs(x.get(field));
        if let Some(n) = code_num(&s, prefix) {
            max = max.max(n);
            let w = s.len() - prefix.len() - s[prefix.len()..].trim_start_matches(|c: char| c.is_ascii_digit()).len();
            if kind != "task" {
                width = width.max(w);
            }
        }
    }
    format!("{prefix}{:0width$}", max + 1, width = width)
}

/// Thut le dang dung cua file JSON (so dau cach dau dong thu 2), mac dinh 2.
fn json_indent(text: &str) -> usize {
    text.lines().nth(1).map(|l| l.len() - l.trim_start_matches(' ').len()).filter(|n| *n > 0).unwrap_or(2)
}

fn to_json_text(v: &Value, indent: usize, newline: bool) -> String {
    use serde::Serialize;
    let pad = " ".repeat(indent);
    let mut buf = Vec::new();
    let fmt = serde_json::ser::PrettyFormatter::with_indent(pad.as_bytes());
    let mut ser = serde_json::Serializer::with_formatter(&mut buf, fmt);
    v.serialize(&mut ser).expect("serialize journal");
    let mut s = String::from_utf8(buf).expect("utf8");
    if newline {
        s.push('\n');
    }
    s
}

/// Ket qua cua add: ma da gan, vi tri chen, journal moi.
struct Added {
    code: String,
    front: bool,
    journal: Value,
}

/// Them mot muc vao journal (ham thuan, khong doc/ghi dia - de test).
fn add_entry(mut j: Value, kind: &str, mut entry: serde_json::Map<String, Value>, items_extra: &[String], session: Option<&str>, today: &str) -> Result<Added, String> {
    let key = add_key(kind).ok_or_else(|| format!("loai '{kind}' khong co (D, C, E, V, Q, log, need, task)"))?;
    let obj = j.as_object_mut().ok_or("journal.json khong phai object")?;
    let arr_v = obj.entry(key.to_string()).or_insert_with(|| json!([]));
    let items = arr_v.as_array_mut().ok_or_else(|| format!("journal.json: '{key}' khong phai mang"))?;
    let field = if kind == "task" { "code" } else { code_field(items) };
    let mut code = String::new();
    match kind {
        "log" => {
            entry.entry("date").or_insert_with(|| json!(today));
            if !entry.contains_key("title") {
                return Err("log can --set title=...".into());
            }
            let mut its: Vec<Value> = entry.remove("items").and_then(|v| v.as_array().cloned()).unwrap_or_default();
            its.extend(items_extra.iter().map(|s| json!(s)));
            if its.is_empty() {
                return Err("log can it nhat mot --item \"...\"".into());
            }
            entry.insert("items".into(), Value::Array(its));
        }
        "need" => {
            if !entry.contains_key("text") {
                return Err("need can --set text=... (title, kind tuy chon)".into());
            }
            entry.entry("title").or_insert_with(|| json!(""));
        }
        _ => {
            // ma: nguoi dung dua thi kiem trung, khong thi tu danh so
            let given = entry.get(field).or_else(|| entry.get("id")).map(|v| vs(Some(v)));
            code = match given {
                Some(c) if !c.is_empty() => {
                    if items.iter().any(|x| vs(x.get(field)) == c || vs(x.get("id")) == c) {
                        return Err(format!("ma {c} da co trong '{key}'"));
                    }
                    c
                }
                _ => next_code(kind, items, field),
            };
            if kind == "task" {
                entry.insert("code".into(), json!(code));
                entry.entry("id").or_insert_with(|| json!(code.to_lowercase()));
                entry.entry("status").or_insert_with(|| json!("info"));
                if !entry.contains_key("title") {
                    return Err("task can --set title=...".into());
                }
            } else {
                entry.insert(field.into(), json!(code));
                entry.entry("date").or_insert_with(|| json!(today));
                if kind == "V" {
                    entry.entry("status").or_insert_with(|| json!("open"));
                }
                let need: &[&str] = match kind {
                    "D" => &["what", "why"],
                    "C" => &["spec", "changed", "why"],
                    "E" => &["chosen", "dropped", "why"],
                    "V" => &["issue"],
                    _ => &["question"],
                };
                let miss: Vec<&str> = need.iter().copied().filter(|k| !entry.contains_key(*k)).collect();
                if !miss.is_empty() {
                    return Err(format!("{kind} thieu truong: {} (--set k=v)", miss.join(", ")));
                }
            }
            // ma dung dau muc cho de doc khi mo file
            let mut ordered = serde_json::Map::new();
            ordered.insert(field.into(), entry.remove(field).unwrap());
            if kind == "task" {
                if let Some(id) = entry.remove("id") {
                    ordered.insert("id".into(), id);
                }
            }
            ordered.extend(entry);
            entry = ordered;
        }
    }
    let front = add_at_front(kind, items, field);
    if front {
        items.insert(0, Value::Object(entry));
    } else {
        items.push(Value::Object(entry));
    }
    obj.insert("updated".into(), json!(today));
    if let Some(s) = session {
        obj.insert("session".into(), s.parse::<i64>().map(|n| json!(n)).unwrap_or_else(|_| json!(s)));
    }
    Ok(Added { code, front, journal: j })
}

fn add_cmd(root: &Path, args: &[String]) -> Result<bool, String> {
    let kind = args.get(1).map(|s| s.as_str()).ok_or("add <D|C|E|V|Q|log|need|task> [--set k=v ...] [--json '{..}'] [--json-file f] [--item \"..\"] [--session N] [--build]")?;
    let mut entry = serde_json::Map::new();
    let mut items_extra = Vec::new();
    let mut i = 2;
    while i < args.len() {
        let a = args[i].as_str();
        let val = args.get(i + 1).cloned();
        match a {
            "--set" => {
                let kv = val.ok_or("--set can k=v")?;
                let (k, v) = kv.split_once('=').ok_or_else(|| format!("--set '{kv}': thieu dau ="))?;
                entry.insert(k.trim().to_string(), json!(v));
            }
            "--json" | "--json-file" => {
                let raw = val.ok_or_else(|| format!("{a} can gia tri"))?;
                let text = if a == "--json" { raw } else { read_text(Path::new(&raw))? };
                let v: Value = serde_json::from_str(&text).map_err(|e| format!("{a}: JSON loi {e}"))?;
                entry.extend(v.as_object().ok_or_else(|| format!("{a}: can mot object"))?.clone());
            }
            "--item" => items_extra.push(val.ok_or("--item can noi dung")?),
            "--session" | "--root" => {}
            "--build" | "--reformat" => {
                i += 1;
                continue;
            }
            _ => return Err(format!("add: doi so la '{a}'")),
        }
        i += 2;
    }
    let p = root.join("data/journal.json");
    let raw = fs::read_to_string(&p).map_err(|e| format!("{}: {e}", p.display()))?;
    let crlf = raw.contains("\r\n");
    let text = raw.replace("\r\n", "\n");
    let j: Value = serde_json::from_str(&text).map_err(|e| format!("{}: JSON loi {e}", p.display()))?;
    // file viet tay (vd moi object mot dong) se doi dinh dang khi ghi lai: chi lam khi co --reformat
    let indent = json_indent(&text);
    if to_json_text(&j, indent, text.ends_with('\n')) != text && !args.iter().any(|a| a == "--reformat") {
        return Err(format!(
            "{}: dinh dang khong theo json.dumps(indent={indent}); ghi lai se doi dinh dang ca file - chay lai voi --reformat de chap nhan mot lan",
            p.display()
        ));
    }
    let session = opt(args, "--session");
    let r = add_entry(j, kind, entry, &items_extra, session.as_deref(), &today())?;
    let mut out = to_json_text(&r.journal, indent, text.ends_with('\n'));
    if crlf {
        out = out.replace('\n', "\r\n");
    }
    fs::write(&p, out).map_err(|e| format!("{}: {e}", p.display()))?;
    let what = if r.code.is_empty() { kind.to_string() } else { r.code.clone() };
    println!("them {what} vao data/journal.json ({}); updated {}", if r.front { "dau mang" } else { "cuoi mang" }, today());
    if args.iter().any(|a| a == "--build") {
        let b = build(root)?;
        for w in &b.warn {
            eprintln!("canh bao: {w}");
        }
        if !b.warn.is_empty() {
            return Err(format!("--build (strict): {} canh bao, khong ghi trang", b.warn.len()));
        }
        fs::write(&b.out, &b.page).map_err(|e| format!("{}: {e}", b.out.display()))?;
        println!("ok {}", b.summary);
    }
    Ok(true)
}

fn today() -> String {
    // ngay theo gio may (UTC+7 cho Viet Nam) tu SystemTime, khong can chrono
    let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0) + 7 * 3600;
    let days = secs.div_euclid(86400);
    let (y, m, d) = civil(days);
    format!("{:02}/{:02}/{}", d, m, y)
}

fn civil(z: i64) -> (i64, u32, u32) {
    // Howard Hinnant, days_from_civil nguoc
    let z = z + 719468;
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

// ---------------------------------------------------------------- main
fn opt(args: &[String], k: &str) -> Option<String> {
    args.iter().position(|a| a == k).and_then(|i| args.get(i + 1)).cloned()
}

fn run() -> Result<bool, String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let root = PathBuf::from(opt(&args, "--root").unwrap_or_else(|| ".".into()));
    match args.first().map(|s| s.as_str()) {
        Some("build") | Some("check") => audio2md::cmd(&root, &args),
        Some("journal") => run_journal(&root, &args[1..]),
        _ => Err("dung: audio2md-html build [--root <repo>] [--out audio2md.html] [--strict] | check | journal build|check|init|add ...".into()),
    }
}

fn run_journal(root: &Path, args: &[String]) -> Result<bool, String> {
    let root = root.to_path_buf();
    match args.first().map(|s| s.as_str()) {
        Some("build") | Some("check") => {
            // check --json: mot JSON ra stdout, khong canh bao ra stderr; loi du lieu nang -> JSON loi, ma 1
            if args[0] == "check" && args.iter().any(|a| a == "--json") {
                let r = match build(&root) {
                    Ok(r) => r,
                    Err(e) => {
                        println!("{}", serde_json::to_string_pretty(&json!({"ok": false, "error": e})).unwrap());
                        return Ok(false);
                    }
                };
                println!("{}", serde_json::to_string_pretty(&report_json(&r.stats, &r.warn)).unwrap());
                return Ok(r.warn.is_empty());
            }
            let r = build(&root)?;
            for w in &r.warn {
                eprintln!("canh bao: {w}");
            }
            if args[0] == "build" {
                if args.iter().any(|a| a == "--strict") && !r.warn.is_empty() {
                    return Err(format!("--strict: {} canh bao, khong ghi file", r.warn.len()));
                }
                fs::write(&r.out, &r.page).map_err(|e| format!("{}: {e}", r.out.display()))?;
                println!("ok {}", r.summary);
            } else {
                println!("check {} ({} canh bao)", r.summary, r.warn.len());
            }
            Ok(r.warn.is_empty())
        }
        Some("init") => {
            let title = opt(&args, "--title").ok_or("init --title \"<ten>\" --slug <slug> --out implementation-<Ten>.html")?;
            let slug = opt(&args, "--slug").ok_or("thieu --slug")?;
            let out = opt(&args, "--out").ok_or("thieu --out")?;
            init(&root, &title, &slug, &out)?;
            Ok(true)
        }
        Some("add") => add_cmd(&root, args),
        _ => Err("dung: audio2md-html journal build|check|init|add [--root <du an>] [check --json]".into()),
    }
}

fn main() -> ExitCode {
    match run() {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::from(1),
        Err(e) => {
            eprintln!("loi: {e}");
            ExitCode::from(2)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn m(pairs: &[(&str, &str)]) -> serde_json::Map<String, Value> {
        pairs.iter().map(|(k, v)| (k.to_string(), json!(v))).collect()
    }
    #[test]
    fn add_d_moi_nhat_tren_cung() {
        let j = json!({"updated": "01/11/2026", "D": [{"id": "D12", "what": "b"}, {"id": "D03", "what": "a"}]});
        let r = add_entry(j, "D", m(&[("what", "x"), ("why", "y")]), &[], None, "12/11/2026").unwrap();
        assert_eq!(r.code, "D13");
        assert!(r.front);
        assert_eq!(vs(r.journal["D"][0].get("id")), "D13");
        assert_eq!(vs(r.journal.get("updated")), "12/11/2026");
        assert_eq!(vs(r.journal["D"][0].get("date")), "12/11/2026");
    }
    #[test]
    fn add_q_tang_dan_cuoi_mang_va_do_rong() {
        let j = json!({"Q": [{"id": "Q098", "question": "a"}, {"id": "Q099", "question": "b"}]});
        let r = add_entry(j, "Q", m(&[("question", "c")]), &[], Some("4"), "12/11/2026").unwrap();
        assert_eq!(r.code, "Q100");
        assert!(!r.front);
        assert_eq!(r.journal["session"], json!(4));
    }
    #[test]
    fn add_mang_rong_va_v_mac_dinh_open() {
        let r = add_entry(json!({}), "V", m(&[("issue", "thieu so lieu")]), &[], None, "12/11/2026").unwrap();
        assert_eq!(r.code, "V01");
        assert_eq!(vs(r.journal["V"][0].get("status")), "open");
    }
    #[test]
    fn add_loi_thieu_truong_va_trung_ma() {
        assert!(add_entry(json!({"D": []}), "D", m(&[("what", "x")]), &[], None, "12/11/2026").is_err());
        let j = json!({"D": [{"id": "D01", "what": "a"}]});
        assert!(add_entry(j, "D", m(&[("id", "D01"), ("what", "x"), ("why", "y")]), &[], None, "12/11/2026").is_err());
        assert!(add_entry(json!({}), "X", m(&[]), &[], None, "12/11/2026").is_err());
    }
    #[test]
    fn add_log_theo_ngay_va_task() {
        let j = json!({"log": [{"date": "29/10/2026", "title": "a", "items": []}, {"date": "11/11/2026", "title": "b", "items": []}],
                       "tasks": [{"id": "t1", "code": "T1", "title": "a", "status": "ok"}, {"id": "t2b", "code": "T2b", "title": "b", "status": "ok"}]});
        let r = add_entry(j, "log", m(&[("title", "Phiên 4")]), &["mục 1".to_string()], None, "12/11/2026").unwrap();
        assert!(!r.front, "log dang tang dan theo ngay -> chen cuoi");
        let r = add_entry(r.journal, "task", m(&[("title", "c")]), &[], None, "12/11/2026").unwrap();
        assert_eq!(r.code, "T3");
        assert_eq!(vs(r.journal["tasks"][2].get("id")), "t3");
        assert!(add_entry(r.journal, "log", m(&[("title", "x")]), &[], None, "12/11/2026").is_err(), "log thieu item");
    }
    #[test]
    fn add_truong_code_khi_khong_co_id() {
        let j = json!({"D": [{"code": "D02", "what": "b"}, {"code": "D01", "what": "a"}]});
        let r = add_entry(j, "D", m(&[("what", "x"), ("why", "y")]), &[], None, "12/11/2026").unwrap();
        assert_eq!(vs(r.journal["D"][0].get("code")), "D03");
        assert!(r.journal["D"][0].get("id").is_none());
    }
    #[test]
    fn json_giu_thut_le() {
        let t1 = "{
 \"a\": [
  1
 ]
}
";
        assert_eq!(json_indent(t1), 1);
        let v: Value = serde_json::from_str(t1).unwrap();
        assert_eq!(to_json_text(&v, 1, true), t1);
    }
    #[test]
    fn init_5_nhom_10_pane() {
        let (j, site) = init_data("Thu", "thu", "implementation-Thu.html", "12/11/2026");
        let tabs = arr(&site, "tabs");
        assert_eq!(tabs.iter().map(|t| vs(t.get("id"))).collect::<Vec<_>>(), vec!["tq", "task", "qd", "vd", "nk"]);
        let panes: Vec<String> = tabs.iter().flat_map(|t| arr(t, "subs").iter().map(|s| vs(s.get(0)))).collect();
        assert_eq!(panes.len(), 10);
        let secs: Vec<&str> = INIT_SECS.iter().map(|(id, _)| *id).collect();
        assert_eq!(panes, secs, "moi pane phai co file section mau, cung thu tu");
        // task mau trung id voi pane de pill trang thai hien tren tieu de pane
        assert_eq!(vs(arr(&j, "tasks")[0].get("id")), "t1");
        for k in ["title", "eyebrow", "hero_note", "updated", "session", "tasks", "D", "C", "E", "V", "Q", "log", "need_know"] {
            assert!(j.get(k).is_some(), "journal mau thieu khoa {k}");
        }
    }
    #[test]
    fn split_pipe_in_code() {
        assert_eq!(split_row("| a | `x|y` | b\\|c |"), vec!["a", "`x|y`", "b|c"]);
    }
    #[test]
    fn inline_basic() {
        assert_eq!(inline("**a** `b<c` [[ok|xong]] {cam:x}"), r#"<b>a</b> <code>b&lt;c</code> <span class="pill ok">xong</span> <span class="cam">x</span>"#);
        assert_eq!(inline("M<sub>u</sub> = $R_b b x (h_0 - x/2)$ va `$ok`"), r#"M<sub>u</sub> = $R_b b x (h_0 - x/2)$ va <code>$ok</code>"#);
        assert_eq!(inline("$a<b$ **x**"), r#"$a&lt;b$ <b>x</b>"#);
    }
    #[test]
    fn civil_date() {
        assert_eq!(civil(20757), (2026, 10, 31));
    }

    fn stats_mau() -> Stats {
        Stats {
            out: "implementation-X.html".into(),
            bytes: 12345,
            tabs: 6,
            panes: 29,
            counts: vec![("D", 6), ("C", 2), ("E", 3), ("V", 3), ("Q", 8)],
        }
    }

    fn canh_bao_mau() -> Vec<String> {
        vec![
            "thieu data/html/sections/tong-quan.md".to_string(),
            "thieu manh data/html/fragments/cay-thu-muc.html (directive @@cay_thu_muc)".to_string(),
            "link #khong-co trong trang: khong thay id".to_string(),
        ]
    }

    #[test]
    fn json_bao_cao_du_khoa() {
        let v = report_json(&stats_mau(), &canh_bao_mau());
        for k in ["ok", "out", "bytes", "tabs", "panes", "counts", "errors", "truncated"] {
            assert!(v.get(k).is_some(), "thieu khoa {k}");
        }
        assert_eq!(v["ok"].as_bool(), Some(false));
        assert_eq!(v["out"].as_str(), Some("implementation-X.html"));
        assert_eq!(v["bytes"].as_u64(), Some(12345));
        assert_eq!(v["tabs"].as_u64(), Some(6));
        assert_eq!(v["panes"].as_u64(), Some(29));
        let c = v["counts"].as_object().unwrap();
        assert_eq!(c.len(), 5);
        for (k, n) in [("D", 6), ("C", 2), ("E", 3), ("V", 3), ("Q", 8)] {
            assert_eq!(c.get(k).and_then(|x| x.as_u64()), Some(n), "counts.{k}");
        }
        let errs = v["errors"].as_array().unwrap();
        assert_eq!(errs.len(), 3);
        for e in errs {
            assert!(e.get("what").is_some());
            assert!(e.get("fix").is_some());
        }
        assert_eq!(v["truncated"].as_bool(), Some(false));

        // khong canh bao -> ok true, errors rong, out van giu
        let sach = report_json(&stats_mau(), &[]);
        assert_eq!(sach["ok"].as_bool(), Some(true));
        assert_eq!(sach["errors"].as_array().unwrap().len(), 0);
    }

    #[test]
    fn json_cat_50_canh_bao() {
        let nhieu: Vec<String> = (0..51).map(|i| format!("canh bao thu {i}")).collect();
        let (errs, truncated) = errors_json(&nhieu);
        assert_eq!(errs.len(), MAX_ERRORS);
        assert!(truncated);

        let vua_du: Vec<String> = (0..50).map(|i| format!("canh bao thu {i}")).collect();
        let (errs, truncated) = errors_json(&vua_du);
        assert_eq!(errs.len(), 50);
        assert!(!truncated);
    }

    #[test]
    fn goi_y_sua_theo_canh_bao() {
        assert_eq!(fix_for("thieu data/html/sections/tong-quan.md"), "tạo data/html/sections/tong-quan.md");
        assert_eq!(
            fix_for("thieu manh data/html/fragments/cay-thu-muc.html (directive @@cay_thu_muc)"),
            "tạo fragments/cay-thu-muc.html"
        );
        assert_eq!(fix_for("link #khong-co trong trang: khong thay id"), "sửa href hoặc thêm id");
        assert_eq!(fix_for("canh bao khac"), "");
    }
}
